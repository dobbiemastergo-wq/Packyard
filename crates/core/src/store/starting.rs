//! Makes a new pack out of a list of projects, such as the player's favourites.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;

use super::{
    LeftOut, ShaderMod, Store,
    adding::{Gathering, put_in},
    claims::Claims,
    fitting::WOULDNT_START,
    read_pack, write_pack,
};
use crate::{
    Api, Error, Item, Kind, Loader, Pack, Progress, Result,
    api::hash_file,
    halt::WorkFolder,
    resolve::{NOTHING_ADDED, Wanted},
};

/// A new pack that was made with a list of projects.
#[derive(Debug, Serialize)]
pub struct Started {
    pub pack: Pack,
    /// What couldn't be in it, and why.
    pub left_out: Vec<LeftOut>,
    pub notes: Vec<String>,
}

impl Store {
    /// Makes a pack with these projects and everything they need. What doesn't work
    /// with the rest is left out. If the work fails or is stopped, there is no pack.
    pub async fn create_with(
        &self,
        api: &Api,
        name: &str,
        (minecraft, loader, loader_version): (&str, Loader, Option<&str>),
        items: &[Item],
        progress: Progress<'_>,
    ) -> Result<Started> {
        let temp = self.temp()?;
        // The pack is made in there, and only moves to the others once it's done.
        let inside = Store {
            root: temp.path.clone(),
            beside: temp.path.clone(),
            claims: Claims::default(),
            held: None,
        };
        let id = inside
            .create(api, name, minecraft, loader, loader_version)
            .await?
            .id;
        let (left_out, notes) = inside.fill(api, &id, items, progress).await?;
        let pack = inside.get(&id)?;
        fs::rename(temp.path.join(&id), self.root.join(&id))?;
        Ok(Started {
            pack,
            left_out,
            notes,
        })
    }

    async fn fill(
        &self,
        api: &Api,
        id: &str,
        items: &[Item],
        progress: Progress<'_>,
    ) -> Result<(Vec<LeftOut>, Vec<String>)> {
        let folder = self.folder(id)?;
        let game = folder.join("files");
        let (mut left_out, mut notes) = (Vec::new(), Vec::new());
        // Files of attempts that failed, so that they aren't downloaded again.
        let mut have: HashMap<String, PathBuf> = HashMap::new();
        let mut attempts: Vec<WorkFolder> = Vec::new();

        // Tries everything at once. If that doesn't work, it tries each half, until
        // only what is in the way is left.
        let mut groups = vec![items.to_vec()];
        groups.retain(|group| !group.is_empty());
        while let Some(group) = groups.pop() {
            let pack = read_pack(&folder)?;
            let mut wanted: Vec<Wanted> = group
                .iter()
                .map(|i| Wanted::new(i.kind, &i.project_id))
                .collect();
            if group.iter().any(|i| i.kind == Kind::Shader)
                && let ShaderMod::Missing { project, .. } = self.shader_mod(api, id).await?
            {
                wanted.push(Wanted::new(Kind::Mod, &project));
            }
            let temp = self.temp()?;
            let gathering = Gathering {
                api: &api.with_local(have.clone()),
                pack: &pack,
                game: &game,
                temp: &temp.path,
                exact: None,
            };
            let reason = match gathering.run(wanted, Vec::new(), progress).await {
                Ok(gathered) => {
                    notes.extend(gathered.notes.iter().cloned());
                    notes.extend(gathered.fit.missing());
                    let mut pack = pack;
                    let mut switched_on = Vec::new();
                    put_in(
                        &gathered,
                        &temp.path,
                        &game,
                        &folder,
                        &mut pack,
                        &mut switched_on,
                    )?;
                    continue;
                }
                Err(Error::Message(why)) => why,
                Err(error) if error.is_not_found() => "It is no longer on Modrinth".into(),
                Err(error) => return Err(error),
            };
            match <[Item; 1]>::try_from(group) {
                Ok([item]) => left_out.push(LeftOut {
                    title: item.title,
                    reason: reason
                        .trim_start_matches(WOULDNT_START)
                        .trim_end_matches(NOTHING_ADDED)
                        .to_owned(),
                }),
                Err(group) => {
                    let (first, second) = group.split_at(group.len() / 2);
                    groups.extend([second.to_vec(), first.to_vec()]);
                    for kind in Kind::ALL {
                        keep_files(&temp.path.join(kind.folder()), &mut have)?;
                    }
                    attempts.push(temp);
                }
            }
        }

        // One that an earlier group needed was still asked for.
        let mut pack = read_pack(&folder)?;
        for file in &mut pack.files {
            let project = file.project_id.as_ref();
            if items.iter().any(|i| Some(&i.project_id) == project) {
                file.automatic = false;
            }
        }
        write_pack(&folder, &pack)?;
        Ok((left_out, notes))
    }
}

fn keep_files(folder: &Path, have: &mut HashMap<String, PathBuf>) -> Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        have.insert(hash_file(&path)?.1, path);
    }
    Ok(())
}
