use std::task::Poll;

use duplex_core::Peer;
use duplex_core::definition::ErrorCode;
use duplex_transport::frame::{MessageSegment, Rejection};
use duplex_transport::{Driver, Error};

use super::{RejectionSender, ResponseSender};
use crate::channel::context::ExchangeContext;
use crate::channel::dispatch::DeadlineTimer;
use crate::channel::output::FrameOutput;
use crate::channel::session::SegmentWrite;
use crate::exchange::{ItemSource, RESPONSE_STREAM};
use crate::keys::EntryId;

const NO_REFRESH: bool = false;

pub(in crate::channel) struct ResponseItemWriter<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
    close_on_overload: &'a dyn Fn(ErrorCode),
}

impl<'a, P: Peer, D: Driver> ResponseItemWriter<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: ExchangeContext<'a, P, D>,
        close_on_overload: &'a dyn Fn(ErrorCode),
    ) -> Self {
        Self {
            exchange,
            close_on_overload,
        }
    }

    pub(in crate::channel) fn write_items(
        &self,
        id: EntryId,
        items: &mut dyn ItemSource,
    ) -> Result<(), Error> {
        let sender = ResponseSender::new(self.exchange, self.close_on_overload);
        let (target, session) = match sender.find_response_target(id, NO_REFRESH, None) {
            Poll::Ready(target) => target?,
            Poll::Pending => unreachable!("only taking credit waits"),
        };
        let transport = self.exchange.transport()?;
        let mut credit = self.exchange.store.streams().take_all_credit(id)?;
        let segment = MessageSegment::ResponseItem;
        let limit = FrameOutput::<P, D>::limit_of(self.exchange.settings, target.requirements);
        let frame_options = sender.create_frame_options(&target, &session);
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

        let advanced = item_count > target.item_count;

        self.exchange.store.streams().finish_bulk_items(
            id,
            RESPONSE_STREAM,
            credit,
            item_count,
            |type_id| {
                advanced
                    .then(|| {
                        DeadlineTimer::<D>::compute_deadline::<P>(
                            self.exchange.transport,
                            self.exchange.settings,
                            type_id,
                        )
                    })
                    .flatten()
            },
        );

        if let Err(error) = &result {
            RejectionSender::new(self.exchange, self.close_on_overload)
                .reject_inbound(id, Rejection::from_error(error));
        }

        result
    }
}
