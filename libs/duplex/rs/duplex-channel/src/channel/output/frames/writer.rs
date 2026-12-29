use duplex_core::definition::ErrorCode;
use duplex_core::{MessageRequirementTable, Peer};
use duplex_transport::endpoint::{EndpointTransport, FrameSettings};
use duplex_transport::frame::{MessageSegment, OutboxEncoder};
use duplex_transport::{Driver, Error};

use super::FrameOptions;
use crate::channel::context::ExchangeContext;
use crate::channel::options::ChannelSettings;
use crate::channel::output::FlushOutcome;
use crate::codec::{ErrorMapper, Payload};
use crate::keys::EntryId;

pub(in crate::channel) struct FrameOutput<'a, P: Peer, D: Driver> {
    exchange: &'a ExchangeContext<'a, P, D>,
    transport: &'a EndpointTransport<D>,
}

impl<'a, P: Peer, D: Driver> FrameOutput<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: &'a ExchangeContext<'a, P, D>,
        transport: &'a EndpointTransport<D>,
    ) -> Self {
        Self {
            exchange,
            transport,
        }
    }

    pub(in crate::channel) fn limit_of(
        settings: &ChannelSettings,
        requirements: &MessageRequirementTable,
    ) -> usize {
        if settings.validation.output_limit {
            requirements.limit as usize
        } else {
            usize::MAX
        }
    }

    pub(in crate::channel) fn validate_segment(
        settings: &ChannelSettings,
        requirements: &MessageRequirementTable,
        segment: MessageSegment,
        value: &dyn Payload,
        item_count: u32,
    ) -> Result<(), Error> {
        if !settings.validation.output {
            return Ok(());
        }

        value
            .validate(requirements.validation(segment))
            .map_err(ErrorMapper::map_validation)?;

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

    pub(in crate::channel) fn write_segment(
        &self,
        id: EntryId,
        options: &FrameOptions,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        on_commit: impl FnOnce(),
    ) -> Result<(), Error> {
        let generation = self
            .exchange
            .lifecycle
            .current_generation()
            .ok_or_else(|| self.exchange.end_error())?;

        self.write_segment_with_generation(id, generation, options, write, on_commit)
    }

    #[inline]
    pub(in crate::channel) fn write_segment_with_generation(
        &self,
        id: EntryId,
        generation: u64,
        options: &FrameOptions,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        on_commit: impl FnOnce(),
    ) -> Result<(), Error> {
        self.try_write_frame(
            FrameSettings {
                bundle: options.bundle,
                connection: Some(options.connection),
                minor: options.minor,
                limit: self.exchange.settings.max_message,
            },
            write,
            || {
                self.exchange.verify_generation(generation)?;

                // An iterator or codec can end the exchange and reuse both protocol IDs.
                self.exchange.store.streams().verify_output(id)
            },
            on_commit,
        )
    }

    pub(in crate::channel) fn try_write_frame(
        &self,
        target: FrameSettings,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        can_commit: impl FnOnce() -> Result<(), Error>,
        on_commit: impl FnOnce(),
    ) -> Result<(), Error> {
        let exchange = self.exchange;

        match exchange.output.flush_deferred_frames(exchange, None) {
            FlushOutcome::Complete => {}
            FlushOutcome::WaitForCapacity => return Err(Error::Rejection(ErrorCode::Overload)),
            FlushOutcome::SessionEnd => return Err(exchange.end_error()),
        }

        self.transport
            .try_write(target, write, can_commit, on_commit)
    }
}
