use std::task::Poll;

use duplex_core::Peer;
use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_transport::frame::{MessageSegment, Rejection};
use duplex_transport::{Driver, Error};

use super::{RejectionSender, ResponseSender};
use crate::channel::context::ExchangeContext;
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
            if session.packs_items() {
                let max_count = u16::try_from(credit).unwrap_or(u16::MAX);
                let mut written = 0u16;
                let mut deferred_error = None;
                let frame_result = output.write_segment(
                    id,
                    &frame_options,
                    |frames| {
                        frames.set_limit(limit);

                        let (count, item_error) = frames.write_packed_items(
                            FrameKind::ResponseItem,
                            target.exchange_id,
                            max_count,
                            |writer| match writer {
                                Some(writer) => items.peek_write(&mut |value| {
                                    if !transport.has_item_capacity() {
                                        return Err(Error::Rejection(ErrorCode::Overload));
                                    }

                                    // Refresh at each yield. Waiting for the iterator to report exhaustion counts as idle time.
                                    self.exchange.record_activity(id, target.type_id)?;
                                    FrameOutput::<P, D>::validate_segment(
                                        self.exchange.settings,
                                        target.requirements,
                                        segment,
                                        value,
                                        item_count,
                                    )?;

                                    session.encode_segment_body(
                                        segment,
                                        target.type_id,
                                        value,
                                        writer,
                                    )
                                }),
                                None => {
                                    items.advance();
                                    item_count += 1;

                                    None
                                }
                            },
                        )?;

                        written = count;
                        deferred_error = item_error;

                        Ok(())
                    },
                    || {},
                );

                match frame_result {
                    Ok(()) => {
                        credit -= u32::from(written);
                        if let Some(error) = deferred_error {
                            result = Err(error);
                            break;
                        }

                        if written == 0 {
                            break;
                        }
                    }
                    Err(error) => {
                        result = Err(error);
                        break;
                    }
                }

                continue;
            }

            let next = items.write_next(&mut |value| {
                // Refresh at each yield. Waiting for the iterator to report exhaustion counts as idle time.
                self.exchange.record_activity(id, target.type_id)?;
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

        self.exchange
            .store
            .streams()
            .finish_bulk_items(id, RESPONSE_STREAM, credit, item_count);

        if let Err(error) = &result {
            RejectionSender::new(self.exchange, self.close_on_overload)
                .reject_inbound(id, Rejection::from_error(error));
        }

        result
    }
}
