//! What a player can set for every pack, and for one pack.

use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};
use sysinfo::System;

use crate::{Error, Result};

const GIB: u64 = 1024 * 1024 * 1024;
const LEAST_MEMORY: u32 = 2;

/// The size of the game's window. The names are the official launcher's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    pub width: u32,
    pub height: u32,
}

/// What every pack uses, unless it has its own setting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defaults {
    /// In GB. Nothing means that Packyard chooses it for each pack.
    pub memory: Option<u32>,
    /// Nothing means that Minecraft chooses it.
    pub window: Option<Window>,
    /// Extra options for Java.
    pub java_args: String,
    /// Not to ask Windows for the fast graphics card. Every pack uses the same Java,
    /// so a pack can't have its own setting for this.
    pub windows_chooses_card: bool,
    /// To play through the official launcher, also after signing in here.
    pub official_launcher: bool,
}

/// One pack's own settings. A setting that is missing follows [`Defaults`],
/// which is different from one that is there but chooses nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PackSettings {
    #[serde(deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub memory: Option<Option<u32>>,
    #[serde(deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub window: Option<Option<Window>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub java_args: Option<String>,
    /// The Java program to use. There is no default for this, because packs for
    /// other versions of Minecraft need another Java.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub java: Option<PathBuf>,
}

/// Tells `null` apart from a setting that is missing.
fn present<'de, T, D>(value: D) -> std::result::Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    T::deserialize(value).map(Some)
}

impl Defaults {
    pub(crate) fn check(&self) -> Result<()> {
        check_memory(self.memory)?;
        check_window(self.window)?;
        check_java_args(&self.java_args)
    }

    /// What a pack ends up with. `java` stays the pack's own.
    pub(crate) fn with(&self, own: &PackSettings) -> Self {
        Self {
            memory: own.memory.unwrap_or(self.memory),
            window: own.window.unwrap_or(self.window),
            java_args: own.java_args.as_ref().unwrap_or(&self.java_args).clone(),
            windows_chooses_card: self.windows_chooses_card,
            official_launcher: self.official_launcher,
        }
    }
}

impl PackSettings {
    pub(crate) fn check(&self) -> Result<()> {
        Defaults::default().with(self).check()
    }
}

fn check_memory(memory: Option<u32>) -> Result<()> {
    match memory {
        Some(0) => Err(Error::msg("Minecraft needs at least 1 GB of memory")),
        _ => Ok(()),
    }
}

fn check_window(window: Option<Window>) -> Result<()> {
    match window {
        Some(Window { width, height })
            if !(320..=15360).contains(&width) || !(240..=8640).contains(&height) =>
        {
            Err(Error::msg("The window has to be at least 320 by 240"))
        }
        _ => Ok(()),
    }
}

fn check_java_args(args: &str) -> Result<()> {
    let sets_memory = |word: &str| {
        ["-Xmx", "-XX:MaxHeapSize", "-XX:MaxRAM"]
            .iter()
            .any(|start| word.starts_with(start))
    };
    if args.chars().any(char::is_control) {
        return Err(Error::msg("Put the Java options on one line"));
    }
    if args.split_whitespace().any(sets_memory) {
        return Err(Error::msg(
            "Leave the memory out of the Java options. It has its own setting.",
        ));
    }
    // Java would take anything else for the name of the program to run.
    if !args.trim().is_empty() && !args.trim().starts_with('-') {
        return Err(Error::msg("Java options start with a dash, like -Xss2M"));
    }
    Ok(())
}

/// How the official launcher should start a pack.
#[derive(Debug, Default)]
pub struct LaunchOptions {
    /// Whether the player has set anything in Packyard.
    pub(crate) chosen: bool,
    pub(crate) java_args: String,
    pub(crate) java: Option<PathBuf>,
    pub(crate) window: Option<Window>,
    /// A small PNG image.
    pub(crate) icon: Option<Vec<u8>>,
    pub(crate) fast_card: bool,
}

impl LaunchOptions {
    pub(crate) fn check(&self) -> Result<()> {
        match &self.java {
            Some(java) if !java.is_file() => Err(Error::msg(
                "The Java this pack uses is gone. Choose another one in the pack's settings.",
            )),
            _ => Ok(()),
        }
    }
}

pub(crate) fn java_args(memory: u32, extra: &str) -> String {
    let mut args = format!("-Xmx{memory}G");
    // Java refuses to start with two garbage collectors.
    let collector = |word: &str| word.starts_with("-XX:+Use") && word.ends_with("GC");
    if !extra.split_whitespace().any(collector) {
        args += " -XX:+UseG1GC";
    }
    if !extra.trim().is_empty() {
        args = format!("{args} {}", extra.trim());
    }
    args
}

/// Whether these are exactly what Packyard writes when nothing is set.
pub(crate) fn is_automatic(args: &str) -> bool {
    let memory = args.strip_prefix("-Xmx").and_then(|a| a.split_once('G'));
    memory
        .and_then(|(gb, _)| gb.parse().ok())
        .is_some_and(|gb| args == java_args(gb, ""))
}

/// What is known about the memory on this PC, in GB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MemoryAdvice {
    pub total: u32,
    /// With more than this, Windows and other programs run out.
    pub most: u32,
}

impl MemoryAdvice {
    pub fn for_this_pc() -> Self {
        let total = System::new().map_or(0, |mut system| {
            system.refresh_memory();
            system.total_memory()
        });
        // Windows reports a little less than what is in the PC.
        Self::with(total.div_ceil(GIB).try_into().unwrap_or(u32::MAX))
    }

    pub(crate) fn with(total: u32) -> Self {
        let most = total.saturating_sub((total / 4).max(3)).max(LEAST_MEMORY);
        Self { total, most }
    }

    /// What Packyard gives a pack: what it needs, but at most half of the PC's.
    pub fn suggest(self, mods: usize) -> u32 {
        needed_memory(mods).min((self.total / 2).max(LEAST_MEMORY))
    }
}

/// What packs of this size usually need. More than that doesn't make them faster.
pub(crate) fn needed_memory(mods: usize) -> u32 {
    match mods {
        0..=60 => 4,
        61..=120 => 5,
        121..=250 => 6,
        251..=500 => 8,
        _ => 10,
    }
}

/// Whether there is enough free memory to play a pack now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MemoryCheck {
    /// What the pack may use, in GB.
    pub needs: u32,
    /// In bytes.
    pub free: u64,
    pub enough: bool,
}

impl MemoryCheck {
    pub(crate) fn now(needs: u32) -> Self {
        let free = System::new().map(|mut system| {
            system.refresh_memory();
            system.available_memory()
        });
        // If it can't be measured, there is nothing to warn about.
        free.map_or(Self::with(needs, u64::MAX), |free| Self::with(needs, free))
    }

    /// Minecraft rarely fills all of it at once, and Windows can make some room.
    fn with(needs: u32, free: u64) -> Self {
        let enough = free.saturating_add(GIB) >= u64::from(needs) * GIB;
        Self {
            needs,
            free,
            enough,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn suggests_what_fits_the_pack_and_the_pc() {
        for (total, mods, suggested, most) in [
            (4, 10, 2, 2),
            (8, 10, 4, 5),
            (8, 300, 4, 5),
            (16, 0, 4, 12),
            (16, 200, 6, 12),
            (32, 600, 10, 24),
            (0, 0, 2, 2),
        ] {
            let advice = MemoryAdvice::with(total);
            assert_eq!((advice.suggest(mods), advice.most), (suggested, most));
        }
    }

    #[test]
    fn warns_when_memory_is_short() {
        for (needs, free, enough) in [(4, 4, true), (4, 3, true), (4, 2, false), (2, 0, false)] {
            assert_eq!(MemoryCheck::with(needs, free * GIB).enough, enough);
        }
        assert!(MemoryCheck::with(4, u64::MAX).enough);
    }

    #[test]
    fn a_pack_can_choose_automatic_when_the_default_is_not() {
        let defaults = Defaults {
            memory: Some(8),
            java_args: "-Da=b".into(),
            ..Defaults::default()
        };
        let own = |value| serde_json::from_value::<PackSettings>(value).unwrap();
        assert_eq!(defaults.with(&own(json!({}))), defaults);
        let automatic = own(json!({ "memory": null, "java_args": "" }));
        assert_eq!(defaults.with(&automatic), Defaults::default());
        assert_eq!(
            serde_json::to_value(automatic).unwrap(),
            json!({ "memory": null, "java_args": "" })
        );
    }

    #[test]
    fn refuses_java_options_that_would_break_the_game() {
        for bad in ["-Xmx8G", "-Da=b -XX:MaxRAMPercentage=90", "Xss2M", "-a\n-b"] {
            assert!(check_java_args(bad).is_err(), "{bad}");
        }
        for good in [
            "",
            " ",
            "-Xss2M",
            "--add-opens java.base/java.lang=ALL-UNNAMED",
        ] {
            assert!(check_java_args(good).is_ok(), "{good}");
        }
        assert_eq!(java_args(4, " "), "-Xmx4G -XX:+UseG1GC");
        assert!(is_automatic("-Xmx4G -XX:+UseG1GC"));
        for theirs in ["", "-Xmx8G", "-Xmx4G -XX:+UseG1GC -Da=b", "-Xmx4096M"] {
            assert!(!is_automatic(theirs), "{theirs}");
        }
        assert_eq!(java_args(4, "-XX:+UseZGC"), "-Xmx4G -XX:+UseZGC");
        assert_eq!(java_args(6, "-Xss2M"), "-Xmx6G -XX:+UseG1GC -Xss2M");
    }
}
