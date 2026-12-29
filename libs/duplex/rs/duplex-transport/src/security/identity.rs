use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};

use super::handshake::SIGNATURE_LEN;
use super::noise::KEY_LEN;

pub(crate) struct Identity(SigningKey);

impl Identity {
    pub(super) fn public_key(&self) -> [u8; KEY_LEN] {
        self.0.verifying_key().to_bytes()
    }

    pub(super) fn sign(&self, message: &[u8]) -> [u8; SIGNATURE_LEN] {
        self.0.sign(message).to_bytes()
    }

    pub(super) fn from_secret(secret: [u8; KEY_LEN]) -> Self {
        Self(SigningKey::from_bytes(&secret))
    }

    pub(super) fn verifies(key: &VerifyingKey, message: &[u8], signature: &[u8]) -> bool {
        Signature::from_slice(signature)
            .is_ok_and(|signature| key.verify(message, &signature).is_ok())
    }
}
