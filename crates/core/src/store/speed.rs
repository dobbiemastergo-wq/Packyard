//! How fast a pack runs, which mods take the time, and how that changed.

use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{
    Store, read_pack,
    settings::{read, write},
};
use crate::{
    Error, Pack, PackFile, Result,
    crash::{Clue, classes, clues},
    game, jar,
    paths::safe_relative,
    speed::{self, Seen},
};

const RUNS: &str = "speed.json";
const ANSWER: &str = "speed-answer.txt";
const KEPT: usize = 10;
const LENGTH: Duration = Duration::from_secs(60);

/// A mod and the percentage of the time that each part of the game spent in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlowMod {
    pub title: String,
    pub path: String,
    /// Of drawing the picture.
    pub draws: u32,
    /// Of running the world.
    pub world: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedRun {
    /// Milliseconds since 1970.
    pub at: u64,
    /// Frames per second.
    pub fps: u32,
    /// Frames per second during the slowest hundredth of the frames.
    pub low: u32,
    /// The mods that took any time worth telling, the slowest first.
    pub mods: Vec<SlowMod>,
    /// Titles of mods, compared with the measurement before this one.
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub updated: Vec<String>,
    /// Every mod that was on: its title and version.
    had: Vec<(String, Option<String>)>,
}

impl Store {
    /// The measurements of a pack, the newest first.
    pub fn speed_runs(&self, id: &str) -> Result<Vec<SpeedRun>> {
        Ok(read(&self.folder(id)?.join(RUNS))?.unwrap_or_default())
    }

    /// Watches the running game of a pack for a minute.
    pub async fn measure_speed(&self, id: &str) -> Result<SpeedRun> {
        let folder = self.folder(id)?;
        let pid = game::process_of(id).ok_or_else(|| Error::msg("Start the game first"))?;
        let seen = speed::measure(pid, &folder.join(ANSWER), LENGTH).await?;
        let pack = read_pack(&folder)?;
        let mut runs = self.speed_runs(id)?;
        let run = run(&pack, &folder.join("files"), &seen, runs.first())?;
        runs.insert(0, run.clone());
        runs.truncate(KEPT);
        write(&folder.join(RUNS), &serde_json::to_vec(&runs)?)?;
        Ok(run)
    }

    pub fn stop_measuring(&self, id: &str) -> Result<()> {
        let answer = self.folder(id)?.join(ANSWER);
        std::fs::write(speed::stop_file(&answer), "")?;
        Ok(())
    }
}

fn run(pack: &Pack, game: &Path, seen: &Seen, before: Option<&SpeedRun>) -> Result<SpeedRun> {
    let mut frames = seen.frames.clone();
    if frames.len() < 2 {
        return Err(Error::msg(
            "The game drew no frames. Keep its window open while measuring.",
        ));
    }
    frames.sort_unstable_by(|a, b| b.cmp(a));
    let rate = |times: &[u32]| {
        let total: u64 = times.iter().map(|&t| u64::from(t)).sum();
        ((times.len() as u64 * 1_000_000 + total / 2) / total.max(1)) as u32
    };
    let mods: Vec<&PackFile> = pack.files.iter().filter(|f| f.is_active_mod()).collect();
    let had: Vec<_> = mods
        .iter()
        .map(|f| (f.title.clone(), f.version_number.clone()))
        .collect();
    let (mut added, mut removed, mut updated) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(before) = before {
        for (title, version) in &had {
            match before.had.iter().find(|(t, _)| t == title) {
                None => added.push(title.clone()),
                Some((_, old)) if old != version => updated.push(title.clone()),
                Some(_) => {}
            }
        }
        let gone = |(t, _): &&(String, _)| !had.iter().any(|(now, _)| now == t);
        removed = before
            .had
            .iter()
            .filter(gone)
            .map(|(t, _)| t.clone())
            .collect();
    }
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    Ok(SpeedRun {
        at: since.unwrap_or_default().as_millis() as u64,
        fps: rate(&frames),
        low: rate(&frames[..(frames.len() / 100).max(1)]),
        mods: slow_mods(pack, game, &mods, seen)?,
        added,
        removed,
        updated,
        had,
    })
}

/// Counts each look for the mod whose code was running, or that had called the game
/// code that was.
fn slow_mods(pack: &Pack, game: &Path, mods: &[&PackFile], seen: &Seen) -> Result<Vec<SlowMod>> {
    // Each name is read like a line of a crash report.
    let pointed: Vec<Vec<Clue>> = seen
        .names
        .iter()
        .map(|name| clues(&format!("\tat {}(Code.java:1)", name.replace(' ', "."))))
        .collect();
    let wanted = classes(&pointed.concat());
    let mut by_id = HashMap::new();
    let mut by_class = HashMap::new();
    for (index, file) in mods.iter().enumerate() {
        let path = game.join(safe_relative(&file.path)?);
        for own in jar::read(&path, pack.loader).unwrap_or_default() {
            by_id.entry(own.id).or_insert(index);
        }
        for class in jar::find_classes(&path, &wanted).unwrap_or_default() {
            by_class.entry(class).or_insert(index);
        }
    }
    let owner: Vec<Option<usize>> = pointed
        .iter()
        .map(|clues| {
            clues.iter().find_map(|clue| match clue {
                Clue::Id(id) => by_id.get(id),
                Clue::Class(class) => by_class.get(class),
                Clue::File(_) => None,
            })
        })
        .map(|found| found.copied())
        .collect();
    let mut counts = vec![[0usize; 2]; mods.len()];
    for (part, looks) in [&seen.draws, &seen.world].into_iter().enumerate() {
        for look in looks {
            let found = look.iter().find_map(|&n| owner.get(n).copied().flatten());
            if let Some(index) = found {
                counts[index][part] += 1;
            }
        }
    }
    let percent = |count: usize, of: usize| (count * 100 / of.max(1)) as u32;
    let mut slow: Vec<SlowMod> = mods
        .iter()
        .zip(counts)
        .map(|(file, [draws, world])| SlowMod {
            title: file.title.clone(),
            path: file.path.clone(),
            draws: percent(draws, seen.draws.len()),
            world: percent(world, seen.world.len()),
        })
        .filter(|m| m.draws > 0 || m.world > 0)
        .collect();
    slow.sort_by(|a, b| (b.draws.max(b.world), &a.title).cmp(&(a.draws.max(a.world), &b.title)));
    Ok(slow)
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Write};

    use super::*;

    #[test]
    fn says_which_mods_take_the_time_and_what_changed() {
        let game = tempfile::tempdir().unwrap();
        fs::create_dir(game.path().join("mods")).unwrap();
        let jar = |name: &str, id: &str, class: &str| {
            let file = fs::File::create(game.path().join("mods").join(name)).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let info = format!(r#"{{"schemaVersion":1,"id":"{id}","version":"1"}}"#);
            for (path, text) in [("fabric.mod.json", info.as_str()), (class, "")] {
                zip.start_file(path, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        };
        jar("heavy.jar", "heavy", "com/heavy/Draw.class");
        jar("mixed.jar", "mixed", "com/mixed/Main.class");
        let file = |name: &str, version: &str| {
            serde_json::json!({
                "path": format!("mods/{name}.jar"), "title": name, "version_number": version,
                "project_id": null, "version_id": null, "icon_url": null, "url": "",
                "sha1": "", "sha512": "", "size": 0, "automatic": false,
            })
        };
        let pack: Pack = serde_json::from_value(serde_json::json!({
            "id": "6f1c1f0e-0f43-4b4c-9d3b-1f1f6a1f0a11", "name": "Test", "version": "1.0.0",
            "minecraft": "1.21.1", "loader": "fabric", "loader_version": "0.16",
            "files": [file("heavy", "2"), file("mixed", "1")],
        }))
        .unwrap();
        let seen = Seen {
            // 99 frames of 10 ms and one of 100 ms.
            frames: [vec![10_000; 99], vec![100_000]].concat(),
            names: [
                "com.heavy.Draw$Lambda$1/0x1 run",
                "com.heavy.Draw draw",
                "net.minecraft.class_1 handler$abc000$mixed$onTick",
                "java.lang.Thread sleep",
                "com.heavy.Draw$$Lambda run",
            ]
            .map(String::from)
            .to_vec(),
            draws: vec![vec![3, 1], vec![3], vec![4], vec![3]],
            world: vec![vec![3, 2, 1], vec![3]],
        };
        let before = SpeedRun {
            at: 0,
            fps: 0,
            low: 0,
            mods: Vec::new(),
            added: Vec::new(),
            removed: Vec::new(),
            updated: Vec::new(),
            had: vec![("heavy".into(), Some("1".into())), ("gone".into(), None)],
        };

        let now = run(&pack, game.path(), &seen, Some(&before)).unwrap();

        assert_eq!((now.fps, now.low), (92, 10));
        let shares: Vec<_> = now
            .mods
            .iter()
            .map(|m| (&*m.title, m.draws, m.world))
            .collect();
        assert_eq!(shares, [("heavy", 50, 0), ("mixed", 0, 50)]);
        assert_eq!(now.added, ["mixed"]);
        assert_eq!(now.removed, ["gone"]);
        assert_eq!(now.updated, ["heavy"]);
    }
}
