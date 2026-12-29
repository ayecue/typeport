use std::task::Poll;

use duplex_core::definition::{ErrorCode, FrameKind};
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
                            FrameKind::MessageItem,
                            target.exchange_id,
                            max_count,
                            |writer| match writer {
                                Some(writer) => items.peek_write(&mut |value| {
                                    if !transport.has_item_capacity() {
                                        return Err(Error::Rejection(ErrorCode::Overload));
                                    }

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
            .finish_bulk_items(id, MESSAGE_STREAM, credit, item_count);

        if let Err(error) = &result
            && !matches!(error, Error::Invalid(_))
        {
            RequestCancellation::new(self.exchange).cancel_outbound(id, ErrorCode::Cancellation);
        }

        result
    }
}
