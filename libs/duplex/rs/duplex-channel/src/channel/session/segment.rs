use duplex_transport::frame::MessageSegment;

use crate::codec::Payload;

pub(crate) struct SegmentWrite<'a> {
    pub(crate) segment: MessageSegment,
    pub(crate) id: u32,
    pub(crate) type_id: u32,
    pub(crate) value: &'a dyn Payload,
}
