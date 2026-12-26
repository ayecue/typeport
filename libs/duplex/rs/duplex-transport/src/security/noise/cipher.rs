use super::{KEY_LEN, NONCE_LEN, TAG_LEN};
use crate::security::cipher::Cipher;

const COUNTER_OFFSET: usize = 4;

#[derive(Default)]
pub(in crate::security) struct CipherState {
    cipher: Option<Cipher>,
    nonce: u64,
}

impl CipherState {
    pub(in crate::security) fn from_key(key: [u8; KEY_LEN]) -> Self {
        Self {
            cipher: Some(Cipher::new(&key)),
            nonce: 0,
        }
    }

    pub(in crate::security) fn encrypt(&mut self, ad: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let mut message = Vec::with_capacity(plaintext.len() + TAG_LEN);

        message.extend_from_slice(plaintext);
        if let Some(tag) = self.seal(ad, &mut message) {
            message.extend_from_slice(&tag);
        }

        message
    }

    pub(in crate::security) fn decrypt(&mut self, ad: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        let mut message = ciphertext.to_vec();
        let length = self.open(ad, &mut message)?;

        message.truncate(length);

        Some(message)
    }

    /// Without a key, returns `None`. The message is unchanged.
    pub(in crate::security) fn seal(
        &mut self,
        ad: &[u8],
        message: &mut [u8],
    ) -> Option<[u8; TAG_LEN]> {
        let cipher = self.cipher.as_ref()?;
        let tag = cipher.seal(Self::create_nonce(self.nonce), ad, message);

        self.nonce += 1;

        Some(tag)
    }

    /// Without a key, returns the full length. The message is unchanged.
    pub(in crate::security) fn open(&mut self, ad: &[u8], message: &mut [u8]) -> Option<usize> {
        let Some(cipher) = &self.cipher else {
            return Some(message.len());
        };
        let length = cipher.open(Self::create_nonce(self.nonce), ad, message)?;

        self.nonce += 1;

        Some(length)
    }

    fn create_nonce(counter: u64) -> [u8; NONCE_LEN] {
        let mut nonce = [0; NONCE_LEN];

        nonce[COUNTER_OFFSET..].copy_from_slice(&counter.to_le_bytes());

        nonce
    }
}

#[cfg(test)]
#[path = "tests/cipher.rs"]
mod tests;
