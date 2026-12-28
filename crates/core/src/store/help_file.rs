//! One zip to send to whoever is helping: what is in a pack, how it is set, and what
//! the game last said. Nothing about accounts, and private things are taken out.

use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};

use zip::{ZipWriter, write::SimpleFileOptions};

use super::{LogKind, Store};
use crate::{Result, own_log, privacy::clean};

/// The game's own settings, without the server that was last played on.
fn options(game: &Path) -> Option<String> {
    let text = fs::read_to_string(game.join("options.txt")).ok()?;
    let kept = text.lines().filter(|line| !line.starts_with("lastServer:"));
    Some(clean(&kept.collect::<Vec<_>>().join("\n")))
}

impl Store {
    /// The pack, its mods and settings, in words.
    fn about(&self, id: &str, packyard: &str) -> Result<String> {
        let pack = self.get(id)?;
        let mut all = format!(
            "Pack: {}\nMinecraft: {}\nLoader: {} {}\nPackyard: {packyard}\nSystem: {}\nMemory: {} MB\n\nFiles in the pack:\n",
            pack.name,
            pack.minecraft,
            pack.loader.name(),
            pack.loader_version,
            std::env::consts::OS,
            self.memory(id)?,
        );
        for file in &pack.files {
            let version = file.version_number.as_deref().unwrap_or("");
            all.push_str(&format!("- {} {version} ({})\n", file.title, file.path));
        }
        // What is really there, which also shows what was added by hand or switched off.
        let mods = fs::read_dir(self.game_folder(id)?.join("mods"));
        let mut names: Vec<String> = mods
            .into_iter()
            .flatten()
            .flatten()
            .map(|file| file.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        all.push_str("\nIn the mods folder:\n");
        for name in names {
            all.push_str(&format!("- {name}\n"));
        }
        Ok(clean(&all))
    }

    /// Writes the help file to `to`.
    pub fn help_file(&self, id: &str, packyard: &str, to: &Path) -> Result<()> {
        let mut parts = vec![("pack.txt".to_owned(), self.about(id, packyard)?)];
        if let Some(options) = options(&self.game_folder(id)?) {
            parts.push(("options.txt".into(), options));
        }
        if let Some(errors) = own_log::read() {
            parts.push(("packyard.txt".into(), clean(&errors)));
        }
        // The newest of each kind.
        let logs = self.logs(id)?;
        for kind in [LogKind::Log, LogKind::Crash, LogKind::Java] {
            let newest = logs
                .iter()
                .find(|log| log.kind == kind && (kind != LogKind::Log || log.name == "latest.log"));
            // One that can't be read is left out, not the whole file.
            if let Some(log) = newest
                && let Ok(text) = self.read_log(id, &log.name)
            {
                parts.push((log.name.clone(), text.text));
            }
        }

        let mut zip = ZipWriter::new(File::create(to)?);
        for (name, text) in parts {
            zip.start_file(name, SimpleFileOptions::default())?;
            zip.write_all(text.as_bytes())?;
        }
        zip.finish()?;
        Ok(())
    }
}
