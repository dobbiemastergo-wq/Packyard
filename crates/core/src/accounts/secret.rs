//! Keeps a token so that only this Windows user, on this PC, can read it. Windows
//! has the key, and gives it to no one else.

#[cfg(windows)]
mod windows {
    use std::{io, ptr, slice};

    use base64::{Engine, prelude::BASE64_STANDARD};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };

    use crate::{Error, Result};

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            // A token is a few kilobytes at most.
            cbData: data.len() as u32,
            pbData: data.as_ptr().cast_mut(),
        }
    }

    /// Copies what Windows made, and gives its memory back.
    fn take(made: i32, out: CRYPT_INTEGER_BLOB) -> Result<Vec<u8>> {
        if made == 0 {
            return Err(io::Error::last_os_error().into());
        }
        // SAFETY: Windows says it made `cbData` bytes at `pbData`, to be freed with
        // `LocalFree`. They are cleared first, because they can be the token itself.
        unsafe {
            let bytes = slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
            let copy = bytes.to_vec();
            bytes.fill(0);
            LocalFree(out.pbData.cast());
            Ok(copy)
        }
    }

    pub fn lock(secret: &str) -> Result<String> {
        let mut out = blob(&[]);
        // SAFETY: Windows only reads the first blob, which outlives the call, and
        // fills in the last.
        let made = unsafe {
            CryptProtectData(
                &blob(secret.as_bytes()),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        Ok(BASE64_STANDARD.encode(take(made, out)?))
    }

    pub fn unlock(locked: &str) -> Result<String> {
        let unreadable = || Error::msg("Your sign-in couldn't be read");
        let locked = BASE64_STANDARD.decode(locked).map_err(|_| unreadable())?;
        let mut out = blob(&[]);
        // SAFETY: as in `lock`.
        let made = unsafe {
            CryptUnprotectData(
                &blob(&locked),
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        String::from_utf8(take(made, out)?).map_err(|_| unreadable())
    }
}

#[cfg(windows)]
pub use windows::{lock, unlock};

#[cfg(not(windows))]
pub fn lock(_: &str) -> crate::Result<String> {
    Err(crate::Error::msg("Signing in only works on Windows"))
}

#[cfg(not(windows))]
pub fn unlock(_: &str) -> crate::Result<String> {
    Err(crate::Error::msg("Signing in only works on Windows"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_secret() -> crate::Result<()> {
        let locked = lock("M.C5_token")?;
        assert!(!locked.contains("token"));
        assert_eq!(unlock(&locked)?, "M.C5_token");
        assert!(unlock("AAAA").is_err());
        assert!(unlock("not base64!").is_err());
        Ok(())
    }
}
