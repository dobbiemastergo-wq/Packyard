//! A world as a zip, to send to someone. It has the world's folder in it, so it can
//! be unpacked into any Minecraft's worlds, or added to a pack.

use std::{
    ffi::OsString,
    fs::{self, File},
    io,
    path::Path,
};

use walkdir::WalkDir;
use zip::{ZipWriter, write::SimpleFileOptions};

use super::{Store, worlds::existing};
use crate::{Error, Progress, Result, halt};

impl Store {
    pub fn zip_world(
        &self,
        id: &str,
        world: &str,
        to: &Path,
        progress: Progress<'_>,
    ) -> Result<()> {
        let folder = existing(&self.ready_for_worlds(id)?, world)?;
        // Next to it first, so that a failure never replaces a good file.
        let mut temp = OsString::from(to);
        temp.push(".part");
        let temp = Path::new(&temp);
        let result = fill(&folder, world, temp, progress).and_then(|()| {
            // The game may have been started in the meantime.
            self.ready(id)?;
            Ok(fs::rename(temp, to)?)
        });
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result.map_err(|error| match error {
            Error::Stopped => error,
            error => Error::msg(format!("The zip couldn't be made. {error}")),
        })
    }
}

fn fill(world: &Path, name: &str, to: &Path, progress: Progress<'_>) -> Result<()> {
    let mut files = Vec::new();
    for entry in WalkDir::new(world).sort_by_file_name() {
        let entry = entry.map_err(io::Error::from)?;
        // That one is only for the game that has the world open.
        if entry.file_type().is_file() && entry.file_name() != "session.lock" {
            files.push(entry.into_path());
        }
    }
    let mut zip = ZipWriter::new(File::create(to)?);
    progress(0, files.len());
    for (i, file) in files.iter().enumerate() {
        halt::check()?;
        let Ok(inside) = file.strip_prefix(world) else {
            continue;
        };
        let inside = inside.to_string_lossy().replace('\\', "/");
        let mut from = File::open(file)?;
        let large = from.metadata()?.len() >= u32::MAX.into();
        let options = SimpleFileOptions::default().large_file(large);
        zip.start_file(format!("{name}/{inside}"), options)?;
        io::copy(&mut from, &mut zip)?;
        progress(i + 1, files.len());
    }
    zip.finish()?;
    Ok(())
}
