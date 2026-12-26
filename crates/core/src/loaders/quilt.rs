//! Quilt works like Fabric and runs most Fabric mods, but has its own version
//! of Fabric API for Minecraft versions before 26.1.

use std::cmp::Reverse;

use serde::{Deserialize, de::IgnoredAny};

use crate::{Api, Error, Loader, Pack, Result, Version};

const FABRIC_API: &str = "P7dR8mSH";
/// Quilted Fabric API, which contains Fabric API. A pack can't have both.
const QUILTED_FABRIC_API: &str = "qvIfYCYJ";
/// Quilt's server also lists versions it has no version file for.
const PROFILE_TRIES: usize = 5;

impl Api {
    pub(crate) async fn quilt_version(&self, minecraft: &str) -> Result<Option<String>> {
        for version in self
            .quilt_versions(minecraft)
            .await?
            .into_iter()
            .take(PROFILE_TRIES)
        {
            match self
                .get::<IgnoredAny>(self.quilt_profile_url(minecraft, &version), &[])
                .await
            {
                Err(error) if error.is_not_found() => {}
                found => return found.map(|_| Some(version)),
            }
        }
        Ok(None)
    }

    pub(crate) async fn quilt_versions(&self, minecraft: &str) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Entry {
            loader: Build,
        }
        #[derive(Deserialize)]
        struct Build {
            version: String,
        }
        let url = format!("{}/versions/loader/{minecraft}", self.endpoints.quilt);
        let builds: Vec<Entry> = match self.get(url, &[]).await {
            Err(error) if error.is_not_found() => return Ok(Vec::new()),
            builds => builds?,
        };
        Ok(best_first(
            builds.into_iter().map(|b| b.loader.version).collect(),
        ))
    }

    fn quilt_profile_url(&self, minecraft: &str, loader: &str) -> String {
        let quilt = &self.endpoints.quilt;
        format!("{quilt}/versions/loader/{minecraft}/{loader}/profile/json")
    }

    /// The version file the official launcher needs to start Quilt.
    pub(crate) async fn quilt_profile(
        &self,
        minecraft: &str,
        loader: &str,
    ) -> Result<serde_json::Value> {
        let url = self.quilt_profile_url(minecraft, loader);
        self.get(url, &[]).await.map_err(|error| {
            if error.is_not_found() {
                Error::msg(format!(
                    "Quilt {loader} can't be downloaded for Minecraft {minecraft} right now"
                ))
            } else {
                error
            }
        })
    }
}

/// Full releases from new to old, then betas. Quilt's server lists versions in no
/// particular order.
fn best_first(mut versions: Vec<String>) -> Vec<String> {
    versions.sort_by_cached_key(|version| {
        let numbers = version.split(|c: char| !c.is_ascii_digit());
        let numbers: Vec<u32> = numbers.filter_map(|n| n.parse().ok()).collect();
        Reverse((!version.contains('-'), numbers))
    });
    versions
}

/// Whether having one of these projects in a pack means the other isn't needed.
pub fn same_mod(loader: Loader, a: &str, b: &str) -> bool {
    let fabric_api = |id| [FABRIC_API, QUILTED_FABRIC_API].contains(&id);
    a == b || (loader == Loader::Quilt && fabric_api(a) && fabric_api(b))
}

/// What a Quilt pack should get when a mod needs Fabric API.
pub async fn replacement(api: &Api, pack: &Pack, project: &str) -> Result<Option<Version>> {
    if pack.loader != Loader::Quilt || project != FABRIC_API {
        return Ok(None);
    }
    api.best_version(
        QUILTED_FABRIC_API,
        &pack.minecraft,
        pack.loader.accepted_tags(),
    )
    .await
}

/// What a Quilt pack can use when something it needs has no version for it.
/// Quilted Fabric API wasn't made for every Minecraft version, and Quilt runs the
/// original too.
pub async fn fallback(api: &Api, pack: &Pack, project: Option<&str>) -> Result<Option<Version>> {
    if pack.loader != Loader::Quilt || project != Some(QUILTED_FABRIC_API) {
        return Ok(None);
    }
    api.best_version(FABRIC_API, &pack.minecraft, pack.loader.accepted_tags())
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_an_unordered_list_in_order() {
        let sorted = |all: &[&str]| best_first(all.iter().map(|v| (*v).to_owned()).collect());
        assert_eq!(
            sorted(&[
                "0.9.0",
                "0.30.0-beta.2",
                "0.29.2",
                "0.30.0-beta.10",
                "0.29.10"
            ]),
            [
                "0.29.10",
                "0.29.2",
                "0.9.0",
                "0.30.0-beta.10",
                "0.30.0-beta.2"
            ]
        );
        assert_eq!(
            sorted(&["0.4.2+build.9", "0.4.2+build.132"])[0],
            "0.4.2+build.132"
        );
    }
}
