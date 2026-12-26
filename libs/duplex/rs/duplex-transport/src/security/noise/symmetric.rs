use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use super::{CipherState, Hash, PROTOCOL_NAME};

pub(in crate::security) struct SymmetricState {
    chaining_key: Hash,
    hash: Hash,
    cipher: CipherState,
}

impl SymmetricState {
    pub(in crate::security) fn new(prologue: &[u8]) -> Self {
        let mut state = Self {
            chaining_key: *PROTOCOL_NAME,
            hash: *PROTOCOL_NAME,
            cipher: CipherState::default(),
        };

        state.mix_hash(prologue);

        state
    }

    pub(in crate::security) fn hash(&self) -> Hash {
        self.hash
    }

    pub(in crate::security) fn mix_hash(&mut self, data: &[u8]) {
        let mut hasher = Sha256::new();

        hasher.update(self.hash);
        hasher.update(data);
        self.hash = hasher.finalize().into();
    }

    pub(in crate::security) fn mix_key(&mut self, input: &[u8]) {
        let [chaining_key, key] = Self::hkdf(&self.chaining_key, input);

        self.chaining_key = chaining_key;
        self.cipher = CipherState::from_key(key);
    }

    pub(in crate::security) fn encrypt_and_hash(&mut self, plaintext: &[u8]) -> Vec<u8> {
        let ciphertext = self.cipher.encrypt(&self.hash, plaintext);

        self.mix_hash(&ciphertext);

        ciphertext
    }

    pub(in crate::security) fn decrypt_and_hash(&mut self, ciphertext: &[u8]) -> Option<Vec<u8>> {
        let plaintext = self.cipher.decrypt(&self.hash, ciphertext)?;

        self.mix_hash(ciphertext);

        Some(plaintext)
    }

    pub(in crate::security) fn split(&self) -> (CipherState, CipherState) {
        let [initiator, responder] = Self::hkdf(&self.chaining_key, &[]);

        (
            CipherState::from_key(initiator),
            CipherState::from_key(responder),
        )
    }

    fn hkdf(chaining_key: &Hash, input: &[u8]) -> [Hash; 2] {
        let temporary = Self::hmac(chaining_key, &[input]);
        let first = Self::hmac(&temporary, &[&[1]]);
        let second = Self::hmac(&temporary, &[&first, &[2]]);

        [first, second]
    }

    fn hmac(key: &Hash, parts: &[&[u8]]) -> Hash {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes any key");

        for part in parts {
            mac.update(part);
        }

        mac.finalize().into_bytes().into()
    }
}
