//! A pack made from a collection on Modrinth keeps an eye on it, and offers what
//! is added to it later.

use std::{collections::BTreeSet, fs, path::Path};

use serde::{Deserialize, Serialize};

use super::{
    Store, read_pack,
    settings::{read, write},
};
use crate::{Api, Item, Result, resolve};

/// In the folder of the pack, but not in `pack.json`: going back to a backup
/// shouldn't offer again what the player already said no to.
pub(super) const FOLLOWING: &str = "collection.json";

/// The collection that a pack follows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Following {
    /// Of the collection on Modrinth.
    pub id: String,
    pub name: String,
    /// Projects in it that the player has had the choice about.
    pub seen: BTreeSet<String>,
}

/// What a collection has that the pack made from it doesn't know about yet.
#[derive(Debug, Serialize)]
pub struct CollectionNews {
    pub name: String,
    /// The address of its page.
    pub link: String,
    /// Added to it since, and working with this pack.
    pub items: Vec<Item>,
    /// How many more were added but have no version for this pack yet.
    pub waiting: usize,
    /// Why the collection couldn't be looked at.
    pub problem: Option<String>,
}

impl Store {
    pub fn follow(&self, id: &str, following: &Following) -> Result<()> {
        write_following(&self.folder(id)?, following)
    }

    pub fn stop_following(&self, id: &str) -> Result<()> {
        let file = self.folder(id)?.join(FOLLOWING);
        if file.is_file() {
            fs::remove_file(file)?;
        }
        Ok(())
    }

    /// Doesn't offer these again.
    pub fn collection_seen(&self, id: &str, projects: &[String]) -> Result<()> {
        let folder = self.folder(id)?;
        let Some(mut following) = read_following(&folder)? else {
            return Ok(());
        };
        following.seen.extend(projects.iter().cloned());
        write_following(&folder, &following)
    }

    /// Nothing if the pack doesn't follow a collection.
    pub async fn collection_news(&self, api: &Api, id: &str) -> Result<Option<CollectionNews>> {
        let folder = self.folder(id)?;
        let Some(following) = read_following(&folder)? else {
            return Ok(None);
        };
        let mut news = CollectionNews {
            name: following.name,
            link: format!("https://modrinth.com/collection/{}", following.id),
            items: Vec::new(),
            waiting: 0,
            problem: None,
        };
        let found = match api.collection(&news.link).await {
            Ok(found) => found,
            Err(error) => {
                news.problem = Some(error.to_string());
                return Ok(Some(news));
            }
        };
        news.name = found.name;
        let pack = read_pack(&folder)?;
        // What is in the pack by now is settled, also if it is removed later.
        let (had, new): (Vec<Item>, Vec<Item>) = found
            .items
            .into_iter()
            .filter(|i| !following.seen.contains(&i.project_id))
            .partition(|i| resolve::installed(&pack, &i.project_id));
        if !had.is_empty() {
            let had: Vec<String> = had.into_iter().map(|i| i.project_id).collect();
            self.collection_seen(id, &had)?;
        }
        if new.is_empty() {
            return Ok(Some(news));
        }
        match api.which_fit(&new, &pack.minecraft, pack.loader).await {
            Ok(fit) => {
                let all = new.len();
                news.items = new
                    .into_iter()
                    .filter(|i| fit.contains(&i.project_id))
                    .collect();
                news.waiting = all - news.items.len();
            }
            Err(error) => news.problem = Some(error.to_string()),
        }
        Ok(Some(news))
    }
}

fn read_following(folder: &Path) -> Result<Option<Following>> {
    read(&folder.join(FOLLOWING))
}

fn write_following(folder: &Path, following: &Following) -> Result<()> {
    write(
        &folder.join(FOLLOWING),
        &serde_json::to_vec_pretty(following)?,
    )
}
