use std::task::Poll;

use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, Peer};
use duplex_transport::frame::MessageSegment;
use duplex_transport::{Driver, Error};

use super::{RequestCancellation, RequestSender};
use crate::channel::context::ExchangeContext;
use crate::channel::output::{FrameOptions, FrameOutput};
use crate::channel::session::{SegmentWrite, Session};
use crate::exchange::{ItemSource, MESSAGE_STREAM};
use crate::keys::EntryId;

pub(in crate::channel) struct RequestItemWriter<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
}

impl<'a, P: Peer, D: Driver> RequestItemWriter<'a, P, D> {
    pub(in crate::channel) fn new(exchange: ExchangeContext<'a, P, D>) -> Self {
        Self { exchange }
    }

    pub(in crate::channel) fn write_items(
        &self,
        id: EntryId,
        items: &mut dyn ItemSource,
        active_target: Result<Option<(ConnectionId, Session)>, Error>,
    ) -> Result<(), Error> {
        let sender = RequestSender::new(self.exchange);
        let (target, session) = match sender.acquire_output_target(id, None, active_target) {
            Poll::Ready(target) => target?,
            Poll::Pending => unreachable!("only taking credit waits"),
        };
        let transport = self.exchange.transport()?;
        let mut credit = self.exchange.store.streams().take_all_credit(id)?;
        let segment = MessageSegment::MessageItem;
        let limit = FrameOutput::<P, D>::limit_of(self.exchange.settings, target.requirements);
        let frame_options = FrameOptions {
            connection: target.connection,
            bundle: self.exchange.settings.bundle,
            minor: session.minor(),
        };
        let output = FrameOutput::new(&self.exchange, &transport);
        let mut item_count = target.item_count;
        let mut result = Ok(());

        while credit > 0 && transport.has_item_capacity() {
            let next = items.write_next(&mut |value| {
                FrameOutput::<P, D>::validate_segment(
                    self.exchange.settings,
                    target.requirements,
                    segment,
                    value,
                    item_count,
                )?;

                let write = SegmentWrite {
                    segment,
                    id: target.exchange_id,
                    type_id: target.type_id,
                    value,
                };

                output.write_segment(
                    id,
                    &frame_options,
                    |frames| {
                        frames.set_limit(limit);

                        session.write_segment(frames, &write)
                    },
                    || {},
                )
            });

            match next {
                None => break,
                Some(Err(error)) => {
                    result = Err(error);
                    break;
                }
                Some(Ok(())) => {
                    credit -= 1;
                    item_count += 1;
                }
            }
        }

        self.exchange.store.streams().finish_bulk_items(
            id,
            MESSAGE_STREAM,
            credit,
            item_count,
            |_| None,
        );

        if let Err(error) = &result
            && !matches!(error, Error::Invalid(_))
        {
            RequestCancellation::new(self.exchange).cancel_outbound(id, ErrorCode::Cancellation);
        }

        result
    }
}
