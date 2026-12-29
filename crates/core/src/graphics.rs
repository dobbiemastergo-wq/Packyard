//! Lets Minecraft use the fast graphics card of a PC that has two, as many laptops
//! do. Windows keeps a list of which card each program gets, the same one that its
//! own settings change. By itself it often picks the slow one for Java.

use std::path::PathBuf;

use crate::Result;

/// Windows' name for the choice, and for the fast card.
const CHOICE: &str = "GpuPreference=";
const FAST: &str = "2";

/// The choice in a line such as `SwapEffectUpgradeEnable=1;GpuPreference=2;`. The
/// player can have chosen something, and 0 leaves it to Windows.
fn chosen(line: &str) -> Option<&str> {
    let mut parts = line.split(';');
    let choice = parts.find_map(|part| part.strip_prefix(CHOICE))?;
    Some(choice).filter(|choice| *choice != "0")
}

/// The same line with another choice. What else is in it stays.
fn with_choice(line: &str, choice: Option<&str>) -> String {
    let mut parts: Vec<String> = line
        .split(';')
        .filter(|part| !part.is_empty() && !part.starts_with(CHOICE))
        .map(str::to_owned)
        .collect();
    parts.extend(choice.map(|choice| format!("{CHOICE}{choice}")));
    parts.into_iter().map(|part| part + ";").collect()
}

/// The names of the graphics cards in this PC.
#[cfg(not(windows))]
pub fn cards() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
pub fn cards() -> Vec<String> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };

    let mut found: Vec<((u32, u32), String)> = Vec::new();
    // SAFETY: these calls have no conditions, and only give out counted objects.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return Vec::new();
        };
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let Ok(about) = adapter.GetDesc1() else {
                continue;
            };
            let software = about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
            let id = (about.VendorId, about.DeviceId);
            // Windows' stand-in that draws without a card. It doesn't always
            // say it is software.
            let stand_in = id == (0x1414, 0x8c);
            // Some PCs list the same card twice.
            if !software && !stand_in && found.iter().all(|(known, _)| *known != id) {
                let name = String::from_utf16_lossy(&about.Description);
                found.push((id, name.trim_end_matches('\0').trim().to_owned()));
            }
        }
    }
    found.into_iter().map(|(_, name)| name).collect()
}

/// Gives these programs the fast card. What the player chose in Windows itself
/// stays, unless `always`.
pub(crate) fn use_fast(programs: &[PathBuf], always: bool) -> Result<()> {
    change(KEY, programs, |line| {
        (always || chosen(line).is_none()).then(|| with_choice(line, Some(FAST)))
    })
}

/// Leaves the choice for these programs to Windows again.
pub(crate) fn leave_to_windows(programs: &[PathBuf]) -> Result<()> {
    change(KEY, programs, |line| {
        (chosen(line) == Some(FAST)).then(|| with_choice(line, None))
    })
}

const KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

#[cfg(not(windows))]
fn change(_: &str, _: &[PathBuf], _: impl Fn(&str) -> Option<String>) -> Result<()> {
    Ok(())
}

/// `to` gets the line of each program, and returns nothing to leave it as it is.
#[cfg(windows)]
fn change(key: &str, programs: &[PathBuf], to: impl Fn(&str) -> Option<String>) -> Result<()> {
    let failed = |e| crate::Error::msg(format!("Windows didn't save the graphics card: {e}"));
    let key = windows_registry::CURRENT_USER.create(key).map_err(failed)?;
    for program in programs {
        let name = program.to_string_lossy();
        let line = key.get_string(&*name).unwrap_or_default();
        match to(&line) {
            Some(new) if new.is_empty() => key.remove_value(&*name).map_err(failed)?,
            Some(new) if new != line => key.set_string(&*name, &new).map_err(failed)?,
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_the_choice() {
        assert_eq!(with_choice("", Some(FAST)), "GpuPreference=2;");
        let both = "SwapEffectUpgradeEnable=1;GpuPreference=1;";
        assert_eq!(chosen(both), Some("1"));
        let fast = with_choice(both, Some(FAST));
        assert_eq!(fast, "SwapEffectUpgradeEnable=1;GpuPreference=2;");
        assert_eq!(with_choice(&fast, None), "SwapEffectUpgradeEnable=1;");
        assert_eq!(with_choice("GpuPreference=2;", None), "");
        assert_eq!(chosen("GpuPreference=0;"), None);
        assert_eq!(chosen("AutoHDREnable=1;"), None);
    }

    #[cfg(windows)]
    #[test]
    fn writes_what_windows_reads() {
        let key = format!(r"Software\Packyard test {}", uuid::Uuid::new_v4());
        let programs = [PathBuf::from(r"C:\Java 21\bin\javaw.exe")];
        let name = programs[0].to_str().unwrap();
        let now = || {
            let key = windows_registry::CURRENT_USER.open(&key).unwrap();
            key.get_string(name).ok()
        };
        let set = |choice| change(&key, &programs, move |line| Some(with_choice(line, choice)));
        set(Some(FAST)).unwrap();
        assert_eq!(now().as_deref(), Some("GpuPreference=2;"));
        set(None).unwrap();
        assert_eq!(now(), None);
        windows_registry::CURRENT_USER.remove_tree(&key).unwrap();
        // Works on any PC, also one without a graphics card.
        println!("{:?}", cards());
    }
}
