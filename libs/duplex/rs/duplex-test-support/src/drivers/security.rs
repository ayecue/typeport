use duplex_transport::{Security, SecurityRole};

pub const USER_IDENTITY: [u8; 32] = [1; 32];
pub const CALCULATOR_IDENTITY: [u8; 32] = [2; 32];
pub const UNTRUSTED_IDENTITY: [u8; 32] = [9; 32];

pub struct TestSecurity;

impl TestSecurity {
    #[must_use]
    pub fn client_noise(signed_batches: bool) -> Security {
        let security = Security::new(SecurityRole::Initiator)
            .with_identity(USER_IDENTITY)
            .with_pinned_keys(vec![Security::derive_public_key(CALCULATOR_IDENTITY)]);

        if signed_batches {
            security.with_batch_signatures()
        } else {
            security
        }
    }

    #[must_use]
    pub fn untrusted_client_noise(signed_batches: bool) -> Security {
        let security = Security::new(SecurityRole::Initiator)
            .with_identity(USER_IDENTITY)
            .with_pinned_keys(vec![Security::derive_public_key(UNTRUSTED_IDENTITY)]);

        if signed_batches {
            security.with_batch_signatures()
        } else {
            security
        }
    }

    #[must_use]
    pub fn provider_noise(signed_batches: bool) -> Security {
        let security = Security::new(SecurityRole::Responder)
            .with_identity(CALCULATOR_IDENTITY)
            .with_pinned_keys(vec![Security::derive_public_key(USER_IDENTITY)]);

        if signed_batches {
            security.with_batch_signatures()
        } else {
            security
        }
    }
}
