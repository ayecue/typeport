use duplex_core::SecurityLevel;

use super::noise::KEY_LEN;
use super::{EntropyUnavailable, Identity, SecurityRole, handshake, noise};

pub(crate) type VerifyFn = Box<dyn Fn(&[u8; KEY_LEN]) -> bool>;
pub(crate) type Entropy = Box<dyn Fn(&mut [u8]) -> Result<(), EntropyUnavailable>>;

pub struct Security {
    role: SecurityRole,
    identity: Option<Identity>,
    sign_batches: bool,
    verify: Option<VerifyFn>,
    entropy: Entropy,
}

impl Security {
    pub(crate) fn batch_overhead(signed: bool) -> usize {
        noise::TAG_LEN + if signed { handshake::SIGNATURE_LEN } else { 0 }
    }

    #[must_use]
    pub fn new(role: SecurityRole) -> Self {
        Self {
            role,
            identity: None,
            sign_batches: false,
            verify: None,
            entropy: Box::new(|bytes| getrandom::fill(bytes).map_err(|_| EntropyUnavailable)),
        }
    }

    /// Use only for tests.
    #[must_use]
    pub fn with_entropy(
        mut self,
        entropy: impl Fn(&mut [u8]) -> Result<(), EntropyUnavailable> + 'static,
    ) -> Self {
        self.entropy = Box::new(entropy);

        self
    }

    #[must_use]
    pub fn with_identity(mut self, secret: [u8; KEY_LEN]) -> Self {
        self.identity = Some(Identity::from_secret(secret));

        self
    }

    #[must_use]
    pub fn with_verifier(mut self, verify: impl Fn(&[u8; KEY_LEN]) -> bool + 'static) -> Self {
        self.verify = Some(Box::new(verify));

        self
    }

    #[must_use]
    pub fn with_pinned_keys(self, keys: Vec<[u8; KEY_LEN]>) -> Self {
        self.with_verifier(move |key| keys.contains(key))
    }

    #[must_use]
    /// Both peers must enable signing.
    pub fn with_batch_signatures(mut self) -> Self {
        self.sign_batches = true;

        self
    }

    #[must_use]
    pub fn level(&self) -> SecurityLevel {
        if self.verify.is_some() {
            SecurityLevel::Authentication
        } else {
            SecurityLevel::Encryption
        }
    }

    #[must_use]
    pub fn signs_batches(&self) -> bool {
        self.sign_batches
    }

    #[must_use]
    pub fn derive_public_key(secret: [u8; KEY_LEN]) -> [u8; KEY_LEN] {
        ed25519_dalek::SigningKey::from_bytes(&secret)
            .verifying_key()
            .to_bytes()
    }

    pub(crate) fn role(&self) -> SecurityRole {
        self.role
    }

    pub(crate) fn identity(&self) -> Option<&Identity> {
        self.identity.as_ref()
    }

    pub(crate) fn verify_key(&self, key: Option<&[u8; KEY_LEN]>) -> bool {
        match (&self.verify, key) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(verify), Some(key)) => verify(key),
        }
    }

    pub(crate) fn fill_entropy(&self, bytes: &mut [u8]) -> Result<(), EntropyUnavailable> {
        (self.entropy)(bytes)
    }
}
