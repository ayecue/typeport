use chacha20poly1305::aead::{AeadInPlace, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce, Tag};

use crate::security::noise::{KEY_LEN, NONCE_LEN, TAG_LEN};

pub(in crate::security) struct Cipher(ChaCha20Poly1305);

impl Cipher {
    pub(in crate::security) fn new(key: &[u8; KEY_LEN]) -> Self {
        Self(ChaCha20Poly1305::new(Key::from_slice(key)))
    }

    pub(in crate::security) fn seal(
        &self,
        nonce: [u8; NONCE_LEN],
        ad: &[u8],
        message: &mut [u8],
    ) -> [u8; TAG_LEN] {
        self.0
            .encrypt_in_place_detached(Nonce::from_slice(&nonce), ad, message)
            .expect("a batch is within the cipher's limit")
            .into()
    }

    /// `message` contains the ciphertext followed by its tag.
    pub(in crate::security) fn open(
        &self,
        nonce: [u8; NONCE_LEN],
        ad: &[u8],
        message: &mut [u8],
    ) -> Option<usize> {
        let length = message.len().checked_sub(TAG_LEN)?;
        let (ciphertext, tag) = message.split_at_mut(length);

        self.0
            .decrypt_in_place_detached(
                Nonce::from_slice(&nonce),
                ad,
                ciphertext,
                Tag::from_slice(tag),
            )
            .ok()?;

        Some(length)
    }
}
