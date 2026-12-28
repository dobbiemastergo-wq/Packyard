//! A short record of what went wrong in Packyard, for the help file.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use time::OffsetDateTime;

/// Older lines are dropped when the file grows past this.
const MOST: u64 = 200 * 1024;
/// One error is never longer than this.
const LONGEST: usize = 4000;

static FILE: OnceLock<PathBuf> = OnceLock::new();

/// Keeps the record in this folder from now on.
pub fn start(folder: &Path) {
    let _ = FILE.set(folder.join("packyard.log"));
}

/// Adds an error. Without a place to write it, it is left out.
pub fn note(text: &str) {
    if let Some(file) = FILE.get() {
        append(file, text);
    }
}

pub(crate) fn read() -> Option<String> {
    FILE.get().and_then(|file| fs::read_to_string(file).ok())
}

/// Never fails, because it is used when something already went wrong.
fn append(file: &Path, text: &str) {
    if fs::metadata(file).is_ok_and(|about| about.len() > MOST)
        && let Ok(all) = fs::read(file)
    {
        let newest = &all[all.len() / 2..];
        let start = newest
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(0, |at| at + 1);
        let _ = fs::write(file, &newest[start..]);
    }
    let now = OffsetDateTime::now_utc();
    let text: String = text.chars().take(LONGEST).collect();
    // In one write, so that two errors at once don't end up mixed.
    let line = format!(
        "{} {:02}:{:02}:{:02} UTC  {text}\n",
        now.date(),
        now.hour(),
        now.minute(),
        now.second()
    );
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(file) {
        let _ = file.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_errors() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("packyard.log");
        for n in 0..300 {
            append(&file, &format!("error {n} {}", "x".repeat(2000)));
        }
        let kept = fs::read_to_string(&file).unwrap();
        assert!(kept.len() as u64 <= MOST + 3000);
        assert!(kept.contains("error 299 "));
        assert!(!kept.contains("error 0 "));
        assert!(kept.starts_with(|c: char| c.is_ascii_digit()));
    }
}
