use ed25519_dalek::VerifyingKey;

use crate::security::noise::CipherState;

pub(in crate::security) struct HandshakeOutcome {
    pub(in crate::security) send_cipher: CipherState,
    pub(in crate::security) receive_cipher: CipherState,
    pub(in crate::security) remote: Option<VerifyingKey>,
    pub(in crate::security) signs_batches: bool,
}
