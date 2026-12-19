//! Passphrase encryption: Argon2id key derivation + XChaCha20-Poly1305.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

use crate::Error;

pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 24;
pub const TAG_LEN: usize = 16;
/// Bytes encryption adds to a message.
pub const OVERHEAD: usize = SALT_LEN + NONCE_LEN + TAG_LEN;

fn derive_key(passphrase: &str, salt: &[u8]) -> [u8; 32] {
    // 64 MiB, 3 passes: slow enough to make guessing expensive, ~0.2 s on a laptop.
    let params = Params::new(64 * 1024, 3, 1, Some(32)).expect("valid argon2 params");
    let mut key = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .expect("argon2 hashing");
    key
}

/// `salt ‖ nonce ‖ ciphertext+tag`
pub fn seal(plain: &[u8], passphrase: &str) -> Vec<u8> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    rand::fill(&mut salt);
    rand::fill(&mut nonce);
    let key = derive_key(passphrase, &salt);
    let cipher = XChaCha20Poly1305::new_from_slice(&key).expect("32-byte key");
    let ct = cipher
        .encrypt(&XNonce::from(nonce), plain)
        .expect("encryption");
    let mut out = Vec::with_capacity(OVERHEAD + plain.len());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out
}

pub fn open(blob: &[u8], passphrase: &str) -> Result<Vec<u8>, Error> {
    if blob.len() < OVERHEAD {
        return Err(Error::Damaged);
    }
    let (salt, rest) = blob.split_at(SALT_LEN);
    let (nonce, ct) = rest.split_at(NONCE_LEN);
    let key = derive_key(passphrase, salt);
    let cipher = XChaCha20Poly1305::new_from_slice(&key).expect("32-byte key");
    let nonce: [u8; NONCE_LEN] = nonce.try_into().expect("nonce length");
    cipher
        .decrypt(&XNonce::from(nonce), ct)
        .map_err(|_| Error::WrongPassphrase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_wrong_passphrase() {
        let blob = seal(b"meet at dawn", "correct horse");
        assert_eq!(blob.len(), 12 + OVERHEAD);
        assert_eq!(open(&blob, "correct horse").unwrap(), b"meet at dawn");
        assert!(matches!(open(&blob, "wrong"), Err(Error::WrongPassphrase)));
        assert_ne!(
            seal(b"x", "p"),
            seal(b"x", "p"),
            "salt/nonce must be random"
        );
    }
}
