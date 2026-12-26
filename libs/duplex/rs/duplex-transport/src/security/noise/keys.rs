use x25519_dalek::{PublicKey, StaticSecret};

use super::KEY_LEN;

pub(in crate::security) struct KeyPair {
    secret: StaticSecret,
    public: [u8; KEY_LEN],
}

impl KeyPair {
    pub(in crate::security) fn from_secret(secret: [u8; KEY_LEN]) -> Self {
        let secret = StaticSecret::from(secret);
        let public = PublicKey::from(&secret).to_bytes();

        Self { secret, public }
    }

    pub(in crate::security) fn public_key(&self) -> [u8; KEY_LEN] {
        self.public
    }

    pub(in crate::security) fn agree(&self, public: &[u8; KEY_LEN]) -> [u8; KEY_LEN] {
        self.secret
            .diffie_hellman(&PublicKey::from(*public))
            .to_bytes()
    }
}
