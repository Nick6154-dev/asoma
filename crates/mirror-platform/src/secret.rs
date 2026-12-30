//! Encryption tied to the current Windows user (DPAPI).

use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

/// Encrypts `data` so that only the current user can recover it.
pub fn protect(data: &[u8]) -> io::Result<Vec<u8>> {
    let input = blob(data)?;
    let mut output = Blob::empty();
    // SAFETY: `input` points at `data`, which outlives the call and is only
    // read. `output` is writable, and the null parameters are optional.
    let done = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output.0,
        )
    };
    output.finish(done)
}

/// Reverses [`protect`]. Fails for another user or for altered data.
pub fn unprotect(data: &[u8]) -> io::Result<Vec<u8>> {
    let input = blob(data)?;
    let mut output = Blob::empty();
    // SAFETY: as in `protect`.
    let done = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output.0,
        )
    };
    output.finish(done)
}

fn blob(data: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).map_err(io::Error::other)?,
        pbData: data.as_ptr().cast_mut(),
    })
}

/// Memory that Windows allocated for a result.
struct Blob(CRYPT_INTEGER_BLOB);

impl Blob {
    fn empty() -> Self {
        Self(CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        })
    }

    fn finish(self, done: i32) -> io::Result<Vec<u8>> {
        if done == 0 || self.0.pbData.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call succeeded, so `pbData` holds `cbData` bytes that
        // nobody else uses until `drop`.
        let bytes = unsafe { std::slice::from_raw_parts(self.0.pbData, self.0.cbData as usize) };
        Ok(bytes.to_vec())
    }
}

impl Drop for Blob {
    fn drop(&mut self) {
        if !self.0.pbData.is_null() {
            // SAFETY: Windows allocated this block with `LocalAlloc`, and
            // `Blob` is its only owner.
            unsafe { LocalFree(self.0.pbData.cast()) };
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn only_unaltered_data_is_recovered() {
        let secret = [7; 32];
        let mut protected = protect(&secret).unwrap();
        assert!(!protected.windows(secret.len()).any(|part| part == secret));
        assert_eq!(unprotect(&protected).unwrap(), secret);
        let middle = protected.len() / 2;
        protected[middle] ^= 1;
        assert!(unprotect(&protected).is_err());
        assert!(unprotect(b"not protected").is_err());
    }
}
