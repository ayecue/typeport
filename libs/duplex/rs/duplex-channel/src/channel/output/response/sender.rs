use std::task::{Context, Poll, ready};

use duplex_core::Peer;
use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_transport::frame::{MessageSegment, Rejection};
use duplex_transport::{Driver, Error};

use super::RejectionSender;
use crate::channel::context::ExchangeContext;
use crate::channel::output::FrameOutput;
use crate::channel::session::SegmentWrite;
use crate::codec::Payload;
use crate::exchange::RESPONSE_STREAM;
use crate::keys::EntryId;

pub(in crate::channel) struct ResponseSender<'a, P: Peer, D: Driver> {
    pub(super) exchange: ExchangeContext<'a, P, D>,
    close_on_overload: &'a dyn Fn(ErrorCode),
}

impl<'a, P: Peer, D: Driver> ResponseSender<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: ExchangeContext<'a, P, D>,
        close_on_overload: &'a dyn Fn(ErrorCode),
    ) -> Self {
        Self {
            exchange,
            close_on_overload,
        }
    }

    pub(in crate::channel) fn write_response(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        self.write_response_and_release(id, segment, value, false)
    }

    pub(in crate::channel) fn write_response_and_release(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
        release: bool,
    ) -> Result<(), Error> {
        match self.write_segment(id, segment, value, release, None) {
            Poll::Ready(result) => result,
            Poll::Pending => unreachable!("only taking credit waits"),
        }
    }

    pub(in crate::channel) fn write_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        self.write_segment(
            id,
            MessageSegment::ResponseItem,
            value,
            false,
            Some(context),
        )
    }

    fn write_segment(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
        release: bool,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(), Error>> {
        let ends = segment.is_response_end();
        let (target, session) = match ready!(self.find_response_target(id, !ends, context)) {
            Ok(target) => target,
            Err(error) => {
                if release {
                    self.exchange.store.handles().release(id);
                }

                return Poll::Ready(Err(error));
            }
        };
        let write = SegmentWrite {
            segment,
            id: target.exchange_id,
            type_id: target.type_id,
            value,
        };
        let limit = FrameOutput::<P, D>::limit_of(self.exchange.settings, target.requirements);
        let frame_options = self.create_frame_options(&target, &session);

        if ends {
            self.exchange.output.discard_deferred_credit(
                self.exchange.store,
                id,
                FrameKind::MessageCredit,
            );
        }

        let result = FrameOutput::<P, D>::validate_segment(
            self.exchange.settings,
            target.requirements,
            segment,
            value,
            target.item_count,
        )
        .and_then(|()| {
            let transport = self.exchange.transport()?;
            let output = FrameOutput::new(&self.exchange, &transport);

            output.write_segment(
                id,
                &frame_options,
                |frames| {
                    frames.set_limit(limit);

                    session.write_segment(frames, &write)
                },
                || {
                    if ends {
                        // A synchronous submit can deliver a Cancel or reuse the exchange ID.
                        self.exchange.store.handles().finish_inbound(
                            id,
                            &Error::ChannelEnd(ErrorCode::ClosedChannel),
                            release,
                        );
                    }
                },
            )
        });

        match &result {
            Ok(()) if ends => return Poll::Ready(result),
            Ok(()) if segment == MessageSegment::ResponseItem => {
                self.exchange
                    .store
                    .streams()
                    .count_stream_item(id, RESPONSE_STREAM);
            }
            Ok(()) => {}
            Err(error) => {
                RejectionSender::new(self.exchange, self.close_on_overload)
                    .reject_inbound(id, Rejection::from_error(error));
            }
        }

        if release {
            self.exchange.store.handles().release(id);
        }

        Poll::Ready(result)
    }
}
