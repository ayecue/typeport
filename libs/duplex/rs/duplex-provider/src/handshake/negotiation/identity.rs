use duplex_core::ConnectionId;

const RANDOM_WORD_BYTES: usize = 4;
const MULTIPLIER: u32 = 0x93d7_65dd;
const ROTATE: u32 = 15;

pub(super) struct ConnectionIdentity;

impl ConnectionIdentity {
    pub(super) fn derive_id(random: [u8; 16]) -> ConnectionId {
        let hash = random
            .as_chunks::<RANDOM_WORD_BYTES>()
            .0
            .iter()
            .fold(0u32, |hash, word| {
                hash.wrapping_add(u32::from_le_bytes(*word))
                    .wrapping_mul(MULTIPLIER)
            });

        ConnectionId::new(hash.rotate_left(ROTATE)).unwrap_or(ConnectionId::FIRST)
    }
}
