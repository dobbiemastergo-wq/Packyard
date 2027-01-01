//! What has to be done to a pack that goes back to an older Minecraft.

use std::{fs, path::Path};

use walkdir::WalkDir;

use crate::{Result, minecraft::is_older, versions::is_newer};

pub(super) fn goes_back(from: &str, to: &str) -> bool {
    is_older(to, from).unwrap_or_else(|| is_newer(from, to))
}

/// Newer mods can save "not a number" in their settings, such as `easingArg =
/// nan`. The older ones can't read that and stop the game. Without the line they
/// use their own value. A file is replaced, not written into, as a backup can
/// share it.
pub(super) fn forget_nan(config: &Path) -> Result<()> {
    for entry in WalkDir::new(config) {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let toml = path.extension().is_some_and(|e| e == "toml");
        if !toml || !entry.file_type().is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let kept: String = text.split_inclusive('\n').filter(|l| !is_nan(l)).collect();
        if kept != text {
            fs::remove_file(path)?;
            fs::write(path, kept)?;
        }
    }
    Ok(())
}

fn is_nan(line: &str) -> bool {
    let line = line.split('#').next().unwrap_or_default();
    let value = line.split_once('=').map(|(_, value)| value.trim());
    value.is_some_and(|v| matches!(v, "nan" | "+nan" | "-nan"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_out_only_what_an_older_mod_cant_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("rrls.toml");
        let shared = dir.path().join("shared-with-a-backup");
        let text = "[a]\n\teasingArg = nan\n\tname = \"nan\"\n\tspeed = 5.0 # nan\n";
        fs::write(&file, text).unwrap();
        fs::hard_link(&file, &shared).unwrap();
        forget_nan(dir.path()).unwrap();
        let left = "[a]\n\tname = \"nan\"\n\tspeed = 5.0 # nan\n";
        assert_eq!(fs::read_to_string(&file).unwrap(), left);
        assert_eq!(fs::read_to_string(&shared).unwrap(), text);
    }

    #[test]
    fn knows_which_way_the_version_goes() {
        assert!(goes_back("26.3", "1.21.1"));
        assert!(goes_back("1.21.4", "1.21.1"));
        assert!(!goes_back("1.21.1", "26.3"));
        assert!(!goes_back("1.21.1", "1.21.1"));
    }
}
