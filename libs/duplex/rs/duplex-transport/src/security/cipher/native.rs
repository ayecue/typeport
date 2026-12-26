use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};

use crate::security::noise::{KEY_LEN, NONCE_LEN, TAG_LEN};

pub(in crate::security) struct Cipher(LessSafeKey);

impl Cipher {
    pub(in crate::security) fn new(key: &[u8; KEY_LEN]) -> Self {
        let key = UnboundKey::new(&CHACHA20_POLY1305, key).expect("the key has its length");

        Self(LessSafeKey::new(key))
    }

    pub(in crate::security) fn seal(
        &self,
        nonce: [u8; NONCE_LEN],
        ad: &[u8],
        message: &mut [u8],
    ) -> [u8; TAG_LEN] {
        let nonce = Nonce::assume_unique_for_key(nonce);
        let tag = self
            .0
            .seal_in_place_separate_tag(nonce, Aad::from(ad), message)
            .expect("a batch is within the cipher's limit");

        tag.as_ref().try_into().expect("the tag has its length")
    }

    /// `message` contains the ciphertext followed by its tag.
    pub(in crate::security) fn open(
        &self,
        nonce: [u8; NONCE_LEN],
        ad: &[u8],
        message: &mut [u8],
    ) -> Option<usize> {
        let nonce = Nonce::assume_unique_for_key(nonce);
        let plaintext = self.0.open_in_place(nonce, Aad::from(ad), message).ok()?;

        Some(plaintext.len())
    }
}
