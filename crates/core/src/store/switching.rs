//! Switching files in a pack off without removing them. Such a file gets another
//! ending, in the folder and in `pack.json`, so that the game skips it.

use std::{fs, path::PathBuf};

use serde::Serialize;

use super::{
    Store, adding::is_shader_mod, backups::only_looks, read_pack, resource_packs, write_pack,
};
use crate::{
    Error, Kind, Pack, PackFile, Result,
    kind::OFF,
    paths::safe_relative,
    playing,
    resolve::{required, satisfies},
};

#[derive(Debug, Serialize)]
pub struct Switched {
    pub pack: Pack,
    /// Titles of others that were switched on because they are needed.
    pub also: Vec<String>,
}

impl Store {
    /// Switches all of these files on or off, or none if one of them can't be. A
    /// resource pack that is off keeps its name, so it can also be switched on in
    /// the game.
    pub fn switch(&self, id: &str, paths: &[String], on: bool) -> Result<Switched> {
        let folder = self.ready_for(id, only_looks(paths.iter().map(String::as_str)))?;
        // The running game overwrites its settings, so there the file itself has to
        // be switched off.
        let live = playing().iter().any(|p| p == id);
        let mut pack = read_pack(&folder)?;
        let game = folder.join("files");
        let is_look = |f: &PackFile| Kind::of(f) == Some(Kind::ResourcePack);
        let used = resource_packs::in_use(&game, &pack)?;
        let is_used = |f: &PackFile| f.is_on() && (!is_look(f) || used.contains(&f.path));
        let mut chosen = Vec::new();
        for path in paths {
            let at = pack.files.iter().position(|f| f.path == *path);
            let at = at.ok_or_else(|| Error::msg("That file isn't in this pack"))?;
            if is_used(&pack.files[at]) != on {
                chosen.push(at);
            }
        }
        let mut also = Vec::new();
        if on {
            // Shaders don't say that they need a shader mod.
            let is_shader = |i: &usize| Kind::of(&pack.files[*i]) == Some(Kind::Shader);
            let has_one = pack.files.iter().any(|f| is_shader_mod(f) && f.is_on());
            if chosen.iter().any(is_shader)
                && !has_one
                && let Some(i) = pack.files.iter().position(is_shader_mod)
                && !chosen.contains(&i)
            {
                also.push(pack.files[i].title.clone());
                chosen.push(i);
            }
            let start: Vec<&PackFile> = chosen.iter().map(|i| &pack.files[*i]).collect();
            for i in needed_but(&is_used, &pack, &start) {
                if !chosen.contains(&i) {
                    also.push(pack.files[i].title.clone());
                    chosen.push(i);
                }
            }
        }

        // A shader may need its shader mod, which can't change while the game runs.
        if !only_looks(chosen.iter().map(|&i| pack.files[i].path.as_str())) {
            self.ready(id)?;
        }

        let mut moves = Moves::default();
        let mut looks = Vec::new();
        for i in chosen {
            let file = &mut pack.files[i];
            if is_look(file) {
                looks.push(switched(&file.path, true));
                if file.is_on() && (on || !live) {
                    continue;
                }
            }
            let from = game.join(safe_relative(&file.path)?);
            if !from.is_file() {
                return Err(Error::msg(format!(
                    "{} is missing from the pack's folder. Remove it from the pack or add it again.",
                    file.title
                )));
            }
            file.path = switched(&file.path, on);
            moves.make(from, game.join(safe_relative(&file.path)?))?;
        }
        write_pack(&folder, &pack)?;
        moves.keep();
        if !looks.is_empty() {
            resource_packs::set(&game, &pack, &looks, on)?;
        }
        Ok(Switched { pack, also })
    }
}

/// The path of a file once it is switched on or off.
pub(super) fn switched(path: &str, on: bool) -> String {
    let name = path.strip_suffix(OFF).unwrap_or(path);
    format!("{name}{}", if on { "" } else { OFF })
}

/// Places in the pack of what these files need and what is switched off.
pub(super) fn needed_but_off(pack: &Pack, start: &[&PackFile]) -> Vec<usize> {
    needed_but(&PackFile::is_on, pack, start)
}

fn needed_but(is_on: &dyn Fn(&PackFile) -> bool, pack: &Pack, start: &[&PackFile]) -> Vec<usize> {
    let mut queue = start.to_vec();
    let mut found = Vec::new();
    while let Some(file) = queue.pop() {
        for (i, other) in pack.files.iter().enumerate() {
            let is_needed = required(&file.dependencies).any(|d| {
                let ids = d.project_id.as_ref().zip(other.project_id.as_ref());
                ids.is_some_and(|(needed, has)| satisfies(pack, has, needed))
                    || (d.version_id.is_some() && d.version_id == other.version_id)
            });
            if is_needed && !is_on(other) && !found.contains(&i) {
                found.push(i);
                queue.push(other);
            }
        }
    }
    found
}

/// Files that were moved, which go back unless the whole change works out.
#[derive(Default)]
pub(super) struct Moves(Vec<(PathBuf, PathBuf)>);

impl Moves {
    pub fn make(&mut self, from: PathBuf, to: PathBuf) -> Result<()> {
        if to.exists() {
            let name = to.file_name().unwrap_or_default().to_string_lossy();
            return Err(Error::msg(format!(
                "There is already a file called {name} in this pack"
            )));
        }
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::rename(&from, &to).map_err(|error| {
            let name = from.file_name().unwrap_or_default().to_string_lossy();
            Error::msg(format!(
                "Couldn't change {name}. Minecraft or another program may be using it. Turn it \
                 off in the game or close the game, then try again. ({error})"
            ))
        })?;
        self.0.push((from, to));
        Ok(())
    }

    pub fn keep(mut self) {
        self.0.clear();
    }
}

impl Drop for Moves {
    fn drop(&mut self) {
        for (from, to) in self.0.iter().rev() {
            let _ = fs::rename(to, from);
        }
    }
}
