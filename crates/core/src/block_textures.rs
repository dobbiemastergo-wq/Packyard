//! What blocks look like, read from the game that the player has installed. None
//! of it comes with the app.

use std::{collections::HashMap, fs::File, io::Read, path::Path};

use zip::ZipArchive;

use crate::Result;

/// Far more than a block's picture.
const MAX_BYTES: u64 = 1024 * 1024;
const BLOCKS: &str = "assets/minecraft/textures/block/";

/// The pictures of these blocks from the newest release that the launcher has in
/// `folder`, as PNG. Blocks without one are left out, all of them without a game.
pub fn block_textures(folder: &Path, blocks: &[String]) -> Result<HashMap<String, Vec<u8>>> {
    let mut found = HashMap::new();
    let Some(jar) = newest_jar(&folder.join("versions")) else {
        return Ok(found);
    };
    let mut zip = ZipArchive::new(File::open(jar)?)?;
    for block in blocks {
        let plain = block.strip_suffix("_block").unwrap_or(block);
        // Some blocks look different from each side, and a few are named otherwise.
        let names = [
            block.clone(),
            format!("{block}_side"),
            format!("{block}_top"),
            plain.to_owned(),
        ];
        for name in names {
            let Ok(entry) = zip.by_name(&format!("{BLOCKS}{name}.png")) else {
                continue;
            };
            let mut data = Vec::new();
            entry.take(MAX_BYTES).read_to_end(&mut data)?;
            found.insert(block.clone(), data);
            break;
        }
    }
    Ok(found)
}

/// Only releases: what mod loaders add has no pictures of its own.
fn newest_jar(versions: &Path) -> Option<std::path::PathBuf> {
    std::fs::read_dir(versions)
        .ok()?
        .flatten()
        .filter_map(|folder| {
            let name = folder.file_name().into_string().ok()?;
            let parts: Vec<u32> = name
                .split('.')
                .map(|n| n.parse().ok())
                .collect::<Option<_>>()?;
            let jar = folder.path().join(format!("{name}.jar"));
            jar.is_file().then_some((parts, jar))
        })
        .max()
        .map(|(_, jar)| jar)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    #[test]
    fn reads_from_the_newest_release() {
        let folder = tempfile::tempdir().unwrap();
        let jar = |version: &str, files: &[&str]| {
            let at = folder.path().join("versions").join(version);
            std::fs::create_dir_all(&at).unwrap();
            let file = File::create(at.join(format!("{version}.jar"))).unwrap();
            let mut zip = ZipWriter::new(file);
            for name in files {
                zip.start_file(format!("{BLOCKS}{name}.png"), SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(version.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        };
        let asked = ["stone", "snow_block", "melon", "nothing"].map(str::to_owned);
        assert!(block_textures(folder.path(), &asked).unwrap().is_empty());
        jar("1.9", &["stone"]);
        jar("1.21.1", &["stone", "snow", "melon_side"]);
        jar("fabric-loader-9-1.22", &["stone"]);
        let found = block_textures(folder.path(), &asked).unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(found["stone"], b"1.21.1");
    }
}
