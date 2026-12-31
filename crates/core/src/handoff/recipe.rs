//! What Minecraft and the mod loaders say about how to start them: the files in
//! the launcher's `versions` folder. A mod loader's file builds on Minecraft's own.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
};

use serde::Deserialize;

use crate::{Error, Result, paths::safe_relative};

pub const OS: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "osx"
} else {
    "linux"
};
/// What Java says for both Windows 10 and 11, the only ones that Packyard runs on.
const OS_VERSION: &str = "10.0";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Recipe {
    pub id: String,
    pub inherits_from: Option<String>,
    pub main_class: String,
    pub r#type: String,
    pub arguments: Option<Arguments>,
    /// All on one line, before Minecraft 1.13.
    pub minecraft_arguments: Option<String>,
    pub libraries: Vec<Library>,
    pub asset_index: Option<Remote>,
    pub downloads: BTreeMap<String, Remote>,
    pub logging: Logging,
    pub java_version: Option<JavaVersion>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Remote {
    pub id: String,
    pub path: Option<String>,
    pub url: String,
    pub sha1: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Arguments {
    pub game: Vec<Argument>,
    pub jvm: Vec<Argument>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Ruled {
        #[serde(default)]
        rules: Vec<Rule>,
        value: Values,
    },
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Values {
    One(String),
    More(Vec<String>),
}

#[derive(Debug, Deserialize)]
pub struct Rule {
    action: String,
    os: Option<Os>,
    #[serde(default)]
    features: HashMap<String, bool>,
}

#[derive(Debug, Deserialize)]
struct Os {
    name: Option<String>,
    arch: Option<String>,
    version: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Library {
    pub name: String,
    rules: Vec<Rule>,
    /// Where a mod loader's library is, when it has no `downloads`.
    url: Option<String>,
    sha1: Option<String>,
    /// How old Forge says it. The first one is of the file as it is used.
    checksums: Vec<String>,
    downloads: Option<Downloads>,
    /// Which of the `classifiers` holds the parts that aren't Java, by system.
    natives: HashMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Downloads {
    artifact: Option<Remote>,
    classifiers: HashMap<String, Remote>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

/// Settings for what the game logs. For older versions they also close a well-known
/// hole, so the game can't do without.
#[derive(Debug, Deserialize)]
pub struct LoggingClient {
    pub argument: String,
    pub file: Remote,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
}

/// A file in the `libraries` folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub path: PathBuf,
    /// Nothing for one that the mod loader's installer made.
    pub url: Option<String>,
    pub sha1: Option<String>,
}

fn allowed(rules: &[Rule], features: &[&str]) -> bool {
    let fits = |rule: &&Rule| {
        let os = rule.os.as_ref().is_none_or(|os| {
            os.name.as_ref().is_none_or(|name| name == OS)
                && os.arch.as_ref().is_none_or(|arch| arch != "x86")
                && os.version.as_ref().is_none_or(|version| {
                    regex::Regex::new(version).is_ok_and(|v| v.is_match(OS_VERSION))
                })
        });
        let mut wanted = rule.features.iter();
        os && wanted.all(|(name, on)| features.contains(&name.as_str()) == *on)
    };
    // The last one that fits decides.
    let last = rules.iter().rfind(fits);
    rules.is_empty() || last.is_some_and(|rule| rule.action == "allow")
}

/// The options of the game or Java that count here.
pub fn chosen(arguments: &[Argument], features: &[&str]) -> Vec<String> {
    let mut all = Vec::new();
    for argument in arguments {
        match argument {
            Argument::Plain(one) => all.push(one.clone()),
            Argument::Ruled { rules, .. } if !allowed(rules, features) => {}
            Argument::Ruled { value, .. } => match value {
                Values::One(one) => all.push(one.clone()),
                Values::More(more) => all.extend_from_slice(more),
            },
        }
    }
    all
}

impl Library {
    /// Everything but the version, as there can only be one version of a library.
    fn kind(&self) -> String {
        let mut parts: Vec<&str> = self.name.split(':').collect();
        if parts.len() > 2 {
            parts.remove(2);
        }
        parts.join(":")
    }

    fn jar(&self, usual: &str) -> Result<Option<Part>> {
        if let Some(downloads) = &self.downloads {
            // Without one, it only has parts that aren't Java.
            return downloads
                .artifact
                .as_ref()
                .map(|file| self.part(file))
                .transpose();
        }
        let path = maven_path(&self.name)?;
        let base = self.url.as_deref().unwrap_or(usual);
        Ok(Some(Part {
            path: safe_relative(&path)?,
            url: Some(format!("{}/{path}", base.trim_end_matches('/'))),
            sha1: self.sha1.as_ref().or(self.checksums.first()).cloned(),
        }))
    }

    fn part(&self, file: &Remote) -> Result<Part> {
        let path = match &file.path {
            Some(path) => path.clone(),
            None => maven_path(&self.name)?,
        };
        let text = |text: &String| Some(text.clone()).filter(|text| !text.is_empty());
        Ok(Part {
            path: safe_relative(&path)?,
            url: text(&file.url),
            sha1: text(&file.sha1),
        })
    }

    fn native(&self) -> Result<Option<Part>> {
        let Some(name) = self.natives.get(OS) else {
            return Ok(None);
        };
        let name = name.replace("${arch}", "64");
        let classifiers = self.downloads.as_ref().map(|d| &d.classifiers);
        let file = classifiers.and_then(|all| all.get(&name));
        file.map(|file| self.part(file)).transpose()
    }
}

/// Where a library named `group:name:version[:classifier][@extension]` goes, also
/// in the web address.
pub fn maven_path(name: &str) -> Result<String> {
    let (name, extension) = name.split_once('@').unwrap_or((name, "jar"));
    let parts: Vec<&str> = name.split(':').collect();
    let [group, artifact, version, classifier @ ..] = parts.as_slice() else {
        return Err(Error::msg(format!(
            "The mod loader asks for an odd library: {name}"
        )));
    };
    let suffix: String = classifier.iter().map(|c| format!("-{c}")).collect();
    Ok(format!(
        "{}/{artifact}/{version}/{artifact}-{version}{suffix}.{extension}",
        group.replace('.', "/")
    ))
}

/// The files that the game needs.
#[derive(Debug, Default)]
pub struct Libraries {
    pub jars: Vec<Part>,
    /// Zip files with parts that aren't Java, for old versions.
    pub natives: Vec<Part>,
}

/// `recipes` has the mod loader's before Minecraft's own. When both have a library,
/// the mod loader's version counts.
pub fn libraries(recipes: &[Recipe], usual: &str) -> Result<Libraries> {
    let mut found = Libraries::default();
    let mut known = HashSet::new();
    for recipe in recipes {
        let here = recipe.libraries.iter().filter(|l| allowed(&l.rules, &[]));
        let here: Vec<&Library> = here.filter(|l| !known.contains(&l.kind())).collect();
        for library in &here {
            for (list, part) in [
                (&mut found.jars, library.jar(usual)?),
                (&mut found.natives, library.native()?),
            ] {
                list.extend(part.filter(|part| !list.contains(part)));
            }
        }
        // Minecraft's own can have one twice: the Java part, and the rest.
        known.extend(here.iter().map(|library| library.kind()));
    }
    Ok(found)
}

/// The options for Java and for the game, with names such as `${classpath}` still in
/// them. `recipes` has the mod loader's before Minecraft's own.
pub fn arguments(recipes: &[Recipe], features: &[&str]) -> (Vec<String>, Vec<String>) {
    let (mut java, mut game) = (Vec::new(), Vec::new());
    let old = recipes.last().is_none_or(|own| own.arguments.is_none());
    if old {
        java.extend(OLD_JAVA.map(String::from));
    }
    // A line replaces the game's own.
    let line = recipes.iter().find_map(|r| r.minecraft_arguments.as_ref());
    game.extend(
        line.into_iter()
            .flat_map(|l| l.split_whitespace())
            .map(String::from),
    );
    for arguments in recipes.iter().rev().filter_map(|r| r.arguments.as_ref()) {
        java.extend(chosen(&arguments.jvm, features));
        game.extend(chosen(&arguments.game, features));
    }
    if old && features.contains(&SIZED) {
        let size = [
            "--width",
            "${resolution_width}",
            "--height",
            "${resolution_height}",
        ];
        game.extend(size.map(String::from));
    }
    (java, game)
}

/// The window has a size that the player chose.
pub const SIZED: &str = "has_custom_resolution";

/// What the official launcher gives versions that don't say it themselves. The first
/// one makes drivers of Intel's graphics cards recognise the game.
const OLD_JAVA: [&str; 6] = [
    "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump",
    "-Djava.library.path=${natives_directory}",
    "-Dminecraft.launcher.brand=${launcher_name}",
    "-Dminecraft.launcher.version=${launcher_version}",
    "-cp",
    "${classpath}",
];

/// Fills in names such as `${classpath}`. What is filled in is never looked at again,
/// so a pack's name can't ask for the player's token.
pub fn fill_in(text: &str, values: &HashMap<&str, String>) -> String {
    let mut filled = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("${") {
        filled.push_str(before);
        let known = after
            .split_once('}')
            .and_then(|(name, after)| Some((values.get(name)?, after)));
        match known {
            Some((value, after)) => {
                filled.push_str(value);
                rest = after;
            }
            None => {
                filled.push_str("${");
                rest = after;
            }
        }
    }
    filled + rest
}

/// Splits a line with options like a command prompt does.
pub fn words(line: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            c if c.is_whitespace() && !quoted => all.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    all.extend(word);
    all
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn recipe(value: serde_json::Value) -> Recipe {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn follows_the_rules() {
        let rules = |value| serde_json::from_value::<Vec<Rule>>(value).unwrap();
        let other = if OS == "osx" { "linux" } else { "osx" };
        for (value, expected) in [
            (json!([]), true),
            (json!([{ "action": "allow" }]), true),
            (json!([{ "action": "allow", "os": { "name": OS } }]), true),
            (
                json!([{ "action": "allow", "os": { "name": other } }]),
                false,
            ),
            (
                json!([{ "action": "allow" }, { "action": "disallow", "os": { "name": other } }]),
                true,
            ),
            (
                json!([{ "action": "allow" }, { "action": "disallow", "os": { "name": OS } }]),
                false,
            ),
            (
                json!([{ "action": "allow", "os": { "arch": "x86" } }]),
                false,
            ),
            (
                json!([{ "action": "allow", "os": { "name": OS, "version": "^10\\." } }]),
                true,
            ),
            (
                json!([{ "action": "allow", "features": { "is_demo_user": true } }]),
                false,
            ),
            (
                json!([{ "action": "allow", "features": { "has_custom_resolution": true } }]),
                true,
            ),
        ] {
            assert_eq!(
                allowed(&rules(value.clone()), &[SIZED]),
                expected,
                "{value}"
            );
        }
    }

    #[test]
    fn the_mod_loaders_library_replaces_the_games() {
        let loader = recipe(json!({ "libraries": [
            { "name": "org.ow2.asm:asm:9.9", "url": "https://maven.example/", "sha1": "a1" },
            { "name": "made:by-installer:1:client", "downloads": { "artifact": { "path": "made/x.jar", "url": "" } } },
        ] }));
        let own = recipe(json!({ "libraries": [
            { "name": "org.ow2.asm:asm:9.6", "downloads": { "artifact": { "url": "https://l/old", "sha1": "b" } } },
            { "name": "a:sound:1", "downloads": { "artifact": { "url": "https://l/sound", "sha1": "c" } } },
            { "name": "a:sound:1", "natives": { OS: "natives-${arch}" }, "downloads": {
                "artifact": { "url": "https://l/sound", "sha1": "c" },
                "classifiers": { "natives-64": { "path": "a/sound/native.jar", "url": "https://l/native", "sha1": "d" } },
            } },
            { "name": "a:sound:1:natives-windows", "downloads": { "artifact": { "url": "https://l/w", "sha1": "e" } } },
        ] }));
        let found = libraries(&[loader, own], "https://usual").unwrap();
        let paths: Vec<_> = found
            .jars
            .iter()
            .map(|p| p.path.to_string_lossy().replace('\\', "/"))
            .collect();
        assert_eq!(
            paths,
            [
                "org/ow2/asm/asm/9.9/asm-9.9.jar",
                "made/x.jar",
                "a/sound/1/sound-1.jar",
                "a/sound/1/sound-1-natives-windows.jar",
            ]
        );
        assert_eq!(
            found.jars[0].url.as_deref(),
            Some("https://maven.example/org/ow2/asm/asm/9.9/asm-9.9.jar")
        );
        assert_eq!(found.jars[1].url, None);
        assert_eq!(found.natives.len(), 1);
        let outside = recipe(json!({ "libraries": [
            { "name": "a:b:1", "downloads": { "artifact": { "path": "../../x.jar" } } },
        ] }));
        assert!(libraries(&[outside], "").is_err());
    }

    #[test]
    fn knows_old_forges_checksums() {
        let forge = recipe(json!({ "libraries": [
            { "name": "a:scala:1", "url": "https://maven.example/", "checksums": ["f1", "f2"] },
        ] }));
        let found = libraries(&[forge], "").unwrap();
        assert_eq!(found.jars[0].sha1.as_deref(), Some("f1"));
    }

    #[test]
    fn joins_the_options_of_both() {
        let own = recipe(json!({ "arguments": {
            "game": ["--username", "${auth_player_name}", {
                "rules": [{ "action": "allow", "features": { "has_custom_resolution": true } }],
                "value": ["--width", "${resolution_width}"],
            }],
            "jvm": ["-cp", "${classpath}"],
        } }));
        let loader =
            recipe(json!({ "arguments": { "game": ["--fml"], "jvm": ["-DFabric= a b "] } }));
        let (java, game) = arguments(&[loader, own], &[]);
        assert_eq!(java, ["-cp", "${classpath}", "-DFabric= a b "]);
        assert_eq!(game, ["--username", "${auth_player_name}", "--fml"]);

        let old = recipe(json!({ "minecraftArguments": "--username ${auth_player_name}" }));
        let forge = recipe(
            json!({ "minecraftArguments": "--username ${auth_player_name} --tweakClass T" }),
        );
        let (java, game) = arguments(&[forge, old], &[SIZED]);
        assert!(java.contains(&"-Djava.library.path=${natives_directory}".to_owned()));
        let expected = "--username ${auth_player_name} --tweakClass T --width ${resolution_width} --height ${resolution_height}";
        assert_eq!(game.join(" "), expected);
    }

    #[test]
    fn fills_in_only_what_was_asked() {
        let values = HashMap::from([
            ("name", "${token}".to_owned()),
            ("token", "secret".to_owned()),
        ]);
        assert_eq!(
            fill_in("a ${name} ${odd} ${", &values),
            "a ${token} ${odd} ${"
        );
        assert_eq!(fill_in("${token}${token}", &values), "secretsecret");
    }

    #[test]
    fn splits_options() {
        let line = r#"-Xmx4G  -Dpath="C:\My files" "" -x"#;
        assert_eq!(words(line), ["-Xmx4G", r"-Dpath=C:\My files", "", "-x"]);
        assert!(words("  ").is_empty());
    }
}
