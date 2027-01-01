//! Suggests well-known mods that make Minecraft run better. They are checked
//! against the pack in the same way as updates, and can be undone like them.

use futures_util::{StreamExt, TryStreamExt, stream};

use super::*;

const PARALLEL_LOOKUPS: usize = 4;

/// One way to make the game run better, and the mods that do it.
struct Job {
    about: &'static str,
    /// Projects on Modrinth. The first one that fits the pack is suggested.
    projects: &'static [&'static str],
    /// Ids in the game of mods that do this already, or that don't go together
    /// with the ones above.
    done_by: &'static [&'static str],
}

/// OptiFine doesn't say what it is in the way that mods do, so it goes by its name.
const OPTIFINE: &str = "optifine";

const JOBS: [Job; 7] = [
    Job {
        about: "Draws the world much faster, for more FPS",
        // Sodium, and Embeddium for Forge.
        projects: &["AANobbMI", "sk9rgfiA"],
        done_by: &["sodium", "embeddium", "rubidium", "vulkanmod", OPTIFINE],
    },
    Job {
        about: "Speeds up mobs, physics and other game logic",
        // Lithium
        projects: &["gvQqBUqZ"],
        done_by: &["lithium", "canary", "radium"],
    },
    Job {
        about: "Uses less memory",
        // FerriteCore
        projects: &["uXXizFIs"],
        done_by: &["ferritecore"],
    },
    Job {
        about: "Starts the game faster and uses less memory",
        // ModernFix
        projects: &["nmDcB62a"],
        done_by: &["modernfix"],
    },
    Job {
        about: "Skips mobs and chests you can't see",
        // Entity Culling
        projects: &["NNAgCjsB"],
        done_by: &["entityculling"],
    },
    Job {
        about: "Draws text, menus and mobs faster",
        // ImmediatelyFast
        projects: &["5ZwdcRci"],
        done_by: &["immediatelyfast", OPTIFINE],
    },
    Job {
        about: "Saves power while you're in another window",
        // Dynamic FPS
        projects: &["LQ3K71Q1"],
        done_by: &["dynamic_fps"],
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    /// What to pass on to add it.
    pub key: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub about: String,
    /// Titles of mods that it needs and that aren't in the pack yet.
    pub also_adds: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LeftOut {
    pub title: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Faster {
    pub suggestions: Vec<Suggestion>,
    /// Titles of mods in the pack that already do one of these jobs.
    pub have: Vec<String>,
    /// Mods that would fit, but that clash with something in the pack.
    pub left_out: Vec<LeftOut>,
}

impl Store {
    /// Finds mods that would make a pack run better. It downloads them to check
    /// them against the pack, but changes nothing.
    pub async fn faster_mods(&self, api: &Api, id: &str, progress: Progress<'_>) -> Result<Faster> {
        let folder = self.folder(id)?;
        let pack = read_pack(&folder)?;
        let game = folder.join("files");
        let cache = self.faster_cache(id);
        if cache.exists() {
            fs::remove_dir_all(&cache)?;
        }
        fs::create_dir_all(&cache)?;

        let present = present(&pack, &game)?;
        let (mut have, mut lookups) = (Vec::new(), Vec::new());
        for job in &JOBS {
            match present.iter().find(|p| p.does(job)) {
                Some(p) if have.contains(&p.title) => {}
                Some(p) => have.push(p.title.clone()),
                None => lookups.push(find(api, &pack, job)),
            }
        }
        let found: Vec<Option<(Candidate, &str)>> = stream::iter(lookups)
            .buffered(PARALLEL_LOOKUPS)
            .try_collect()
            .await?;
        let (candidates, abouts): (Vec<_>, Vec<_>) = found.into_iter().flatten().unzip();
        download_all(api, &to_download(&candidates), &cache, progress).await?;
        let plan = Plan {
            pack,
            candidates,
            groups: Vec::new(),
        };
        fs::write(cache.join(PLAN), serde_json::to_vec(&plan)?)?;

        let check = Check::new(plan, &game, &cache)?;
        let best = check.best();
        let doubts = check.problems(&best);
        let (mut suggestions, mut left_out) = (Vec::new(), Vec::new());
        for (i, (c, about)) in check.plan.candidates.iter().zip(abouts).enumerate() {
            let Some(own) = c
                .extras
                .iter()
                .find(|f| f.project_id.as_ref() == Some(&c.key))
            else {
                continue;
            };
            let reason = if best.contains(&i) {
                let doubt = doubts.iter().find(|p| p.involved.contains(&own.path));
                doubt.map(|p| p.text.clone())
            } else {
                let with = best.iter().copied().chain([i]).collect();
                let problem = check.fatal(&with).into_iter().next();
                Some(problem.map_or_else(|| "It clashes with this pack.".into(), |p| p.text))
            };
            let title = own.title.clone();
            match reason {
                Some(reason) => left_out.push(LeftOut { title, reason }),
                None => suggestions.push(Suggestion {
                    key: c.key.clone(),
                    title,
                    icon_url: own.icon_url.clone(),
                    about: about.to_owned(),
                    also_adds: c
                        .extras
                        .iter()
                        .filter(|f| f.path != own.path)
                        .map(|f| f.title.clone())
                        .collect(),
                }),
            }
        }
        Ok(Faster {
            suggestions,
            have,
            left_out,
        })
    }

    /// Adds some of the mods that were just suggested, after making a backup.
    /// Either all of them are added or nothing changes.
    pub fn add_faster_mods(&self, id: &str, keys: &[String]) -> Result<Applied> {
        let again = "The pack has changed in the meantime. Press Make it faster again.";
        self.apply(
            id,
            Pick::Keys(keys),
            &self.faster_cache(id),
            "updating",
            again,
        )
    }

    /// Apart from the updates, so that one doesn't throw away the other.
    fn faster_cache(&self, id: &str) -> PathBuf {
        self.root.join(CACHE).join(format!("{id}-faster"))
    }
}

/// A mod in the mods folder, whether Packyard put it there or not.
struct Present {
    title: String,
    project: Option<String>,
    ids: Vec<String>,
}

impl Present {
    fn does(&self, job: &Job) -> bool {
        let project = self.project.as_deref();
        project.is_some_and(|p| job.projects.contains(&p))
            || self.ids.iter().any(|id| job.done_by.contains(&id.as_str()))
    }
}

fn present(pack: &Pack, game: &Path) -> Result<Vec<Present>> {
    let folder = game.join(MODS);
    let mut all = Vec::new();
    if !folder.is_dir() {
        return Ok(all);
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.to_lowercase().ends_with(".jar") {
            continue;
        }
        let listed = pack
            .files
            .iter()
            .find(|f| f.path == format!("{MODS}/{name}"));
        let mods = jar::read(&entry.path(), pack.loader).unwrap_or_default();
        let own: Vec<&Mod> = mods.iter().filter(|m| !m.nested).collect();
        let mut ids: Vec<String> = own.iter().map(|m| m.id.clone()).collect();
        let is_optifine = name.to_lowercase().contains(OPTIFINE);
        if is_optifine {
            ids.push(OPTIFINE.into());
        }
        let title = match (listed, own.first()) {
            (Some(file), _) => file.title.clone(),
            (None, Some(m)) => m.name.clone(),
            (None, None) if is_optifine => "OptiFine".into(),
            (None, None) => name,
        };
        all.push(Present {
            title,
            project: listed.and_then(|f| f.project_id.clone()),
            ids,
        });
    }
    Ok(all)
}

/// The first mod for a job that has a version for this pack, with all it needs.
async fn find<'a>(api: &Api, pack: &Pack, job: &'a Job) -> Result<Option<(Candidate, &'a str)>> {
    for project in job.projects {
        let wanted = Wanted::new(Kind::Mod, project);
        let plan = match plan_all(api, pack, vec![wanted]).await {
            Ok(plan) => plan,
            // It has no version for this pack, or it needs something that hasn't.
            Err(Error::Message(_)) => continue,
            Err(error) if error.is_not_found() => continue,
            Err(error) => return Err(error),
        };
        // The notes are about things that Packyard can't add.
        if plan.files.is_empty() || !plan.notes.is_empty() {
            continue;
        }
        let candidate = Candidate {
            key: (*project).to_owned(),
            file: None,
            extras: plan.files,
            blocked: None,
            absent: None,
            test_version: false,
        };
        return Ok(Some((candidate, job.about)));
    }
    Ok(None)
}
