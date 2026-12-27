//! Saves a picture that the interface drew.

use std::{fs, path::Path};

use base64::{Engine, prelude::BASE64_STANDARD};

use crate::{Error, Result};

/// Writes a `data:image/png;base64,` address to a file.
pub fn save_picture(path: &Path, address: &str) -> Result<()> {
    let data = address.strip_prefix("data:image/png;base64,");
    let png = data.and_then(|data| BASE64_STANDARD.decode(data).ok());
    let png = png.ok_or_else(|| Error::msg("That isn't a picture"))?;
    fs::write(path, png).map_err(|e| Error::msg(format!("Couldn't save the picture: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_the_picture() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("map.png");
        save_picture(&file, "data:image/png;base64,aGVsbG8=").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"hello");
        assert!(save_picture(&file, "hello").is_err());
    }
}
