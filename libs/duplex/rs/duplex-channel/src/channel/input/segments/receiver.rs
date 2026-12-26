use duplex_core::definition::ErrorCode;
use duplex_core::{MessageRequirementTable, Peer};
use duplex_transport::endpoint::EndpointTransport;
use duplex_transport::frame::MessageSegment;
use duplex_transport::{Driver, Error};

use crate::channel::context::ExchangeContext;
use crate::codec::ErrorMapper;

pub(in crate::channel) struct SegmentInput<'a, P: Peer, D: Driver> {
    pub(super) exchange: ExchangeContext<'a, P, D>,
    pub(super) transport: &'a EndpointTransport<D>,
    pub(super) close_on_overload: &'a dyn Fn(ErrorCode),
}

impl<'a, P: Peer, D: Driver> SegmentInput<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: ExchangeContext<'a, P, D>,
        transport: &'a EndpointTransport<D>,
        close_on_overload: &'a dyn Fn(ErrorCode),
    ) -> Self {
        Self {
            exchange,
            transport,
            close_on_overload,
        }
    }

    pub(super) fn validates_input(&self) -> bool {
        self.exchange.settings.validation.input
    }

    pub(super) fn validate_count(
        requirements: &MessageRequirementTable,
        segment: MessageSegment,
        item_count: u32,
    ) -> Result<(), Error> {
        match segment {
            MessageSegment::MessageItem | MessageSegment::ResponseItem => requirements
                .find_items(segment)
                .verify_max_length(item_count as usize + 1),
            MessageSegment::MessageEnd => requirements
                .find_items(MessageSegment::MessageItem)
                .verify_length(item_count as usize),
            MessageSegment::ResponseEnd => requirements
                .find_items(MessageSegment::ResponseItem)
                .verify_length(item_count as usize),
            _ => Ok(()),
        }
        .map_err(ErrorMapper::map_validation)
    }
}
