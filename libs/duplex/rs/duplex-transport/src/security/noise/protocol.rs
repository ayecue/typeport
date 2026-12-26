pub(in crate::security) const PROTOCOL_NAME: &[u8; HASH_LEN] = b"Noise_XX_25519_ChaChaPoly_SHA256";
const HASH_LEN: usize = 32;
pub(in crate::security) const KEY_LEN: usize = 32;
pub(in crate::security) const TAG_LEN: usize = 16;
pub(in crate::security) const NONCE_LEN: usize = 12;

pub(in crate::security) type Hash = [u8; HASH_LEN];
