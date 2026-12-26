use duplex_core::{ErrorCode, MessageSegment, Peer, ProviderSide, Role};
use typecast_core::Codec;

pub trait Migration<C: Codec>: 'static {
    type Older: Peer<Side = ProviderSide>;
    type Newer: Peer<Side = ProviderSide>;

    fn migrate(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        reader: &mut C::Reader<'_>,
        writer: &mut C::Writer,
    ) -> Result<u32, ErrorCode>;

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32>;
}
