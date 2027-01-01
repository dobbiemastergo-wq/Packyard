//! A game that nobody sees, for test starts. On Windows it gets a desktop of its
//! own, so that no window of it, or of a mod in it, ever shows on the screen or
//! takes the keyboard. Everything it started is ended with it.

use std::path::Path;

use crate::{Error, Result};

#[cfg(windows)]
pub(crate) struct Hidden {
    process: windows_sys::Win32::Foundation::HANDLE,
    job: windows_sys::Win32::Foundation::HANDLE,
    desktop: windows_sys::Win32::System::StationsAndDesktops::HDESK,
}

// SAFETY: the handles are only used through `&self`, and Windows lets any thread
// use them.
#[cfg(windows)]
unsafe impl Send for Hidden {}
#[cfg(windows)]
unsafe impl Sync for Hidden {}

#[cfg(windows)]
impl Hidden {
    pub(crate) fn start(program: &Path, arguments: &[String], folder: &Path) -> Result<Self> {
        use std::{os::windows::ffi::OsStrExt, ptr};

        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::{
                JobObjects::{
                    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                    SetInformationJobObject,
                },
                StationsAndDesktops::{CloseDesktop, CreateDesktopW},
                Threading::{
                    CREATE_NO_WINDOW, CREATE_SUSPENDED, CreateProcessW, PROCESS_INFORMATION,
                    ResumeThread, STARTUPINFOW, TerminateProcess,
                },
            },
        };

        let wide = |text: &std::ffi::OsStr| -> Vec<u16> { text.encode_wide().chain([0]).collect() };
        let failed = || {
            let why = std::io::Error::last_os_error().to_string();
            Error::detailed("Java couldn't be started.", &why)
        };
        let mut line = quoted(&program.to_string_lossy());
        for argument in arguments {
            line.push(' ');
            line.push_str(&quoted(argument));
        }
        let mut line = wide(line.as_ref());
        let program = wide(program.as_os_str());
        let folder = wide(folder.as_os_str());
        let mut name = wide(format!("packyard-test-{}", std::process::id()).as_ref());
        // The right to do anything with the desktop.
        const ALL: u32 = 0x1000_0000;

        // SAFETY: every pointer is to a value that lives through the call, and each
        // handle is closed once, here or in `drop`.
        unsafe {
            let desktop =
                CreateDesktopW(name.as_ptr(), ptr::null(), ptr::null(), 0, ALL, ptr::null());
            if desktop.is_null() {
                return Err(failed());
            }
            let job = CreateJobObjectW(ptr::null(), ptr::null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let limited = !job.is_null()
                && SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                ) != 0;
            let mut startup: STARTUPINFOW = std::mem::zeroed();
            startup.cb = size_of::<STARTUPINFOW>() as u32;
            startup.lpDesktop = name.as_mut_ptr();
            let mut made: PROCESS_INFORMATION = std::mem::zeroed();
            // Suspended until it is in the job, so that nothing it starts gets out.
            let started = limited
                && CreateProcessW(
                    program.as_ptr(),
                    line.as_mut_ptr(),
                    ptr::null(),
                    ptr::null(),
                    0,
                    CREATE_SUSPENDED | CREATE_NO_WINDOW,
                    ptr::null(),
                    folder.as_ptr(),
                    &startup,
                    &mut made,
                ) != 0;
            if !started || AssignProcessToJobObject(job, made.hProcess) == 0 {
                let error = failed();
                if started {
                    TerminateProcess(made.hProcess, 1);
                    CloseHandle(made.hThread);
                    CloseHandle(made.hProcess);
                }
                if !job.is_null() {
                    CloseHandle(job);
                }
                CloseDesktop(desktop);
                return Err(error);
            }
            ResumeThread(made.hThread);
            CloseHandle(made.hThread);
            Ok(Self {
                process: made.hProcess,
                job,
                desktop,
            })
        }
    }

    pub(crate) fn running(&mut self) -> bool {
        use windows_sys::Win32::{
            Foundation::WAIT_TIMEOUT, System::Threading::WaitForSingleObject,
        };
        // SAFETY: the handle is open as long as `self` is.
        unsafe { WaitForSingleObject(self.process, 0) == WAIT_TIMEOUT }
    }
}

#[cfg(windows)]
impl Drop for Hidden {
    fn drop(&mut self) {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::{
                JobObjects::TerminateJobObject, StationsAndDesktops::CloseDesktop,
                Threading::WaitForSingleObject,
            },
        };
        // SAFETY: the handles are open and closed only here.
        unsafe {
            TerminateJobObject(self.job, 1);
            // Its files can't be removed while it is still going.
            WaitForSingleObject(self.process, 10_000);
            CloseHandle(self.process);
            CloseHandle(self.job);
            CloseDesktop(self.desktop);
        }
    }
}

/// One argument the way Windows programs take a command line apart again.
#[cfg(any(windows, test))]
fn quoted(argument: &str) -> String {
    if !argument.is_empty() && !argument.contains([' ', '\t', '\n', '"']) {
        return argument.to_owned();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in argument.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        // Backslashes only count as special right before a quote.
        let times = if c == '"' { slashes * 2 + 1 } else { slashes };
        out.extend(std::iter::repeat_n('\\', times));
        slashes = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// Elsewhere there is only a plain process, as the tests use.
#[cfg(not(windows))]
pub(crate) struct Hidden(std::process::Child);

#[cfg(not(windows))]
impl Hidden {
    pub(crate) fn start(program: &Path, arguments: &[String], folder: &Path) -> Result<Self> {
        let null = std::process::Stdio::null;
        let child = std::process::Command::new(program)
            .args(arguments)
            .current_dir(folder)
            .stdin(null())
            .stdout(null())
            .stderr(null())
            .spawn()
            .map_err(|e| Error::detailed("Java couldn't be started.", &e.to_string()))?;
        Ok(Self(child))
    }

    pub(crate) fn running(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}

#[cfg(not(windows))]
impl Drop for Hidden {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_what_windows_would_split() {
        assert_eq!(quoted("-Xmx4G"), "-Xmx4G");
        assert_eq!(quoted("C:\\a b\\"), "\"C:\\a b\\\\\"");
        assert_eq!(quoted("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(quoted(""), "\"\"");
    }
}
