//! Stopping work halfway, and cleaning up after work that was stopped.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use crate::{Error, Result};

thread_local! {
    static CURRENT: RefCell<Option<Stop>> = const { RefCell::new(None) };
}

/// Stops work that can't be stopped by dropping it, because it never waits.
/// Backing up a pack with large worlds is such work.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Runs `work` on this thread. After a stop it fails at the next file it
    /// would copy, and undoes what it did in the same way as after any failure.
    pub fn during<T>(&self, work: impl FnOnce() -> T) -> T {
        struct Reset(Option<Stop>);
        impl Drop for Reset {
            fn drop(&mut self) {
                CURRENT.set(self.0.take());
            }
        }
        let _reset = Reset(CURRENT.replace(Some(self.clone())));
        work()
    }
}

/// Fails if the work on this thread has to stop.
pub(crate) fn check() -> Result<()> {
    let stopped = CURRENT.with_borrow(|stop| stop.as_ref().is_some_and(Stop::is_stopped));
    if stopped { Err(Error::Stopped) } else { Ok(()) }
}

/// A folder that is deleted when this goes away, also when work is stopped.
pub(crate) struct WorkFolder {
    pub path: PathBuf,
}

impl WorkFolder {
    pub fn new(path: PathBuf) -> Result<Self> {
        fs::create_dir(&path)?;
        Ok(Self { path })
    }

    /// One outside the packs, for what is only needed for a moment.
    pub fn in_temp() -> Result<Self> {
        let name = format!("packyard-{}", uuid::Uuid::new_v4());
        Self::new(std::env::temp_dir().join(name))
    }

    /// Turns it into the real thing.
    pub fn keep_as(self, target: &Path) -> Result<()> {
        Ok(fs::rename(&self.path, target)?)
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        if fs::remove_dir_all(&self.path).is_ok() || !self.path.exists() {
            return;
        }
        // After a stop, a last file can still be on its way to the disk, or a
        // virus scanner can still be busy with it.
        let path = self.path.clone();
        thread::spawn(move || {
            for attempt in 1..=20 {
                thread::sleep(Duration::from_millis(500) * attempt);
                if fs::remove_dir_all(&path).is_ok() || !path.exists() {
                    return;
                }
            }
        });
    }
}
