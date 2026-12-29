use std::task::{Context, Poll, ready};

use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_core::{ConnectionId, MessageRequirementTable, Peer};
use duplex_scheduler::Clock;
use duplex_transport::endpoint::EndpointTransport;
use duplex_transport::frame::MessageSegment;
use duplex_transport::{Driver, Error};

use super::RequestCancellation;
use super::target::OutputTarget;
use crate::channel::context::ExchangeContext;
use crate::channel::output::{FrameOptions, FrameOutput};
use crate::channel::session::{SegmentWrite, Session};
use crate::codec::Payload;
use crate::exchange::MESSAGE_STREAM;
use crate::keys::EntryId;

pub(in crate::channel) struct RequestSender<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
}

impl<'a, P: Peer, D: Driver> RequestSender<'a, P, D> {
    pub(in crate::channel) fn new(exchange: ExchangeContext<'a, P, D>) -> Self {
        Self { exchange }
    }

    pub(in crate::channel) fn find_outbound_requirements(
        type_id: u32,
    ) -> &'static MessageRequirementTable {
        P::SEND_REQUIREMENTS
            .get(type_id as usize)
            .copied()
            .unwrap_or(&MessageRequirementTable::NONE)
    }

    pub(super) fn acquire_output_target(
        &self,
        id: EntryId,
        context: Option<&mut Context<'_>>,
        active_target: Result<Option<(ConnectionId, Session)>, Error>,
    ) -> Poll<Result<(OutputTarget, Session), Error>> {
        let (exchange_id, type_id, item_count) = ready!(
            self.exchange
                .store
                .streams()
                .acquire_outbound_stream(id, context)
        )?;
        let Some((connection, session)) = active_target? else {
            return Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)));
        };

        Poll::Ready(Ok((
            OutputTarget {
                exchange_id,
                type_id,
                connection,
                requirements: Self::find_outbound_requirements(type_id),
                item_count,
            },
            session,
        )))
    }

    pub(in crate::channel) fn write_stream(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
        active_target: Result<Option<(ConnectionId, Session)>, Error>,
    ) -> Result<(), Error> {
        match self.write_segment(id, segment, value, None, active_target) {
            Poll::Ready(result) => result,
            Poll::Pending => unreachable!("only taking credit waits"),
        }
    }

    pub(in crate::channel) fn write_item_fast(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
        active_target: Result<Option<(ConnectionId, Session)>, Error>,
        transport: &EndpointTransport<D>,
        generation: u64,
    ) -> Poll<Result<(), Error>> {
        let (exchange_id, type_id, item_count) = match self
            .exchange
            .store
            .streams()
            .acquire_outbound_stream(id, Some(context))
        {
            Poll::Pending => {
                self.exchange
                    .store
                    .deadlines()
                    .pause_timeout(id, || Some(transport.scheduler().now()));

                return Poll::Pending;
            }
            Poll::Ready(Ok(target)) => target,
            Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
        };
        let Some((connection, session)) = active_target? else {
            return Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)));
        };
        let requirements = Self::find_outbound_requirements(type_id);

        FrameOutput::<P, D>::validate_segment(
            self.exchange.settings,
            requirements,
            MessageSegment::MessageItem,
            value,
            item_count,
        )?;

        let limit = FrameOutput::<P, D>::limit_of(self.exchange.settings, requirements);
        let frame_options = FrameOptions {
            connection,
            bundle: self.exchange.settings.bundle,
            minor: session.minor(),
        };
        let result = FrameOutput::new(&self.exchange, transport).write_segment_with_generation(
            id,
            generation,
            &frame_options,
            |frames| {
                frames.set_limit(limit);

                session.write_stream_item(
                    frames,
                    FrameKind::MessageItem,
                    exchange_id,
                    type_id,
                    value,
                )
            },
            || {},
        );

        match &result {
            Ok(()) => {
                self.exchange
                    .store
                    .streams()
                    .count_stream_item(id, MESSAGE_STREAM);
            }
            Err(Error::Invalid(_)) => {}
            Err(_) => {
                RequestCancellation::new(self.exchange)
                    .cancel_outbound(id, ErrorCode::Cancellation);
            }
        }

        Poll::Ready(result)
    }

    #[cold]
    #[inline(never)]
    pub(in crate::channel) fn write_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
        active_target: Result<Option<(ConnectionId, Session)>, Error>,
    ) -> Poll<Result<(), Error>> {
        self.write_segment(
            id,
            MessageSegment::MessageItem,
            value,
            Some(context),
            active_target,
        )
    }

    fn write_segment(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
        context: Option<&mut Context<'_>>,
        active_target: Result<Option<(ConnectionId, Session)>, Error>,
    ) -> Poll<Result<(), Error>> {
        let (target, session) = ready!(self.acquire_output_target(id, context, active_target))?;

        FrameOutput::<P, D>::validate_segment(
            self.exchange.settings,
            target.requirements,
            segment,
            value,
            target.item_count,
        )?;

        let write = SegmentWrite {
            segment,
            id: target.exchange_id,
            type_id: target.type_id,
            value,
        };
        let limit = FrameOutput::<P, D>::limit_of(self.exchange.settings, target.requirements);
        let frame_options = FrameOptions {
            connection: target.connection,
            bundle: self.exchange.settings.bundle,
            minor: session.minor(),
        };
        let result = self.exchange.transport().and_then(|transport| {
            FrameOutput::new(&self.exchange, &transport).write_segment(
                id,
                &frame_options,
                |frames| {
                    frames.set_limit(limit);

                    session.write_segment(frames, &write)
                },
                || {},
            )
        });

        match &result {
            Ok(()) if segment == MessageSegment::MessageItem => {
                self.exchange
                    .store
                    .streams()
                    .count_stream_item(id, MESSAGE_STREAM);
            }
            Err(Error::Invalid(_)) | Ok(()) => {}
            Err(_) => {
                RequestCancellation::new(self.exchange)
                    .cancel_outbound(id, ErrorCode::Cancellation);
            }
        }

        Poll::Ready(result)
    }
}
