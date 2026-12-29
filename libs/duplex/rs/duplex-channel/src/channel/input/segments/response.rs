use duplex_core::Peer;
use duplex_core::definition::ErrorCode;
use duplex_transport::frame::MessageSegment;
use duplex_transport::{Driver, Error};
use typecast_binary::BinaryReader;

use super::SegmentInput;
use super::target::FrameTarget;
use crate::channel::dispatch::SettlementDispatch;
use crate::channel::output::{RequestCancellation, RequestSender};
use crate::channel::session::Session;
use crate::codec::Body;
use crate::exchange::{Event, ResponseAction};
use crate::keys::work::Work;

impl<'a, P: Peer, D: Driver> SegmentInput<'a, P, D> {
    pub(in crate::channel) fn receive_response(
        &self,
        session: &Session,
        segment: MessageSegment,
        exchange_id: u32,
        body: Body,
    ) {
        let (id, payload) = if !self.validates_input() && !session.has_codec() {
            let Some(id) = self.exchange.store.find_response_target(exchange_id) else {
                return;
            };

            (id, Ok(body))
        } else {
            let Some(FrameTarget {
                id,
                type_id,
                requirements,
                item_count,
            }) = self.find_outbound_target(exchange_id)
            else {
                return;
            };
            let payload = session
                .read_segment(segment, type_id, body)
                .and_then(|mut body| {
                    if self.validates_input() {
                        body.validate(requirements.validation(segment), requirements.limit)?;
                        Self::validate_count(requirements, segment, item_count)?;
                    }

                    Ok(body)
                });

            (id, payload)
        };

        if segment.is_response_end() {
            let event = match payload {
                Ok(body) if segment == MessageSegment::Failure => Event::Failure(body),
                Ok(body) => Event::End(body),
                Err(error) => Event::Error(error),
            };

            SettlementDispatch::new(self.exchange).release_on_settle(
                self.transport,
                id,
                event,
                &Error::ChannelEnd(ErrorCode::ClosedChannel),
            );

            return;
        }

        let has_error = payload.is_err();
        let is_start = payload.is_ok() && segment == MessageSegment::ResponseStart;
        let count_item = !is_start && payload.is_ok() && self.validates_input();
        let event = match payload {
            Ok(body) if is_start => Event::Start(body),
            Ok(body) => Event::Item(body),
            Err(error) => Event::Error(error),
        };
        let defer = !is_start && self.transport.has_queued_work();

        match self
            .exchange
            .store
            .streams()
            .deliver_outbound_response_segment(id, is_start, event, count_item, defer)
        {
            ResponseAction::Ignore => {}
            ResponseAction::EnqueueSettlement => {
                self.transport.enqueue(Work::Settlement(id).into_token());
            }
            ResponseAction::CheckError => {
                if !is_start && has_error {
                    RequestCancellation::new(self.exchange)
                        .cancel_outbound(id, ErrorCode::Cancellation);
                }
            }
        }
    }

    pub(in crate::channel) fn receive_response_items(
        &self,
        session: &Session,
        exchange_id: u32,
        count: u16,
        body: &Body,
    ) {
        let segment = MessageSegment::ResponseItem;
        let validates = self.validates_input();
        let defer = self.transport.has_queued_work();

        if !validates && !session.has_codec() {
            let Some(id) = self.exchange.store.find_response_target(exchange_id) else {
                return;
            };
            let mut reader = BinaryReader::new(body.bytes());
            let mut events = (0..count).map(|_| {
                let len = reader.read_length().expect("validated packed item length");
                let start = reader.position();
                let _ = reader.take(len).expect("validated packed item body");

                Event::Item(body.slice(start..start + len))
            });

            let (action, deferred_count) = self
                .exchange
                .store
                .streams()
                .deliver_outbound_response_items(id, &mut events, false, defer);

            if matches!(action, ResponseAction::EnqueueSettlement) {
                for _ in 0..deferred_count {
                    self.transport.enqueue(Work::Settlement(id).into_token());
                }
            }

            return;
        }

        let Some(FrameTarget {
            id,
            type_id,
            requirements,
            mut item_count,
        }) = self.find_outbound_target(exchange_id)
        else {
            return;
        };
        let mut reader = BinaryReader::new(body.bytes());
        let mut remaining = count;
        let mut has_error = false;
        let mut events = std::iter::from_fn(|| {
            if remaining == 0 || has_error {
                return None;
            }

            remaining -= 1;

            let len = reader.read_length().expect("validated packed item length");
            let start = reader.position();
            let _ = reader.take(len).expect("validated packed item body");
            let item = body.slice(start..start + len);
            let payload = session
                .read_segment(segment, type_id, item)
                .and_then(|mut decoded| {
                    if validates {
                        decoded.validate(requirements.validation(segment), requirements.limit)?;
                        Self::validate_count(requirements, segment, item_count)?;
                    }

                    Ok(decoded)
                });

            match payload {
                Ok(decoded) => {
                    if validates {
                        item_count += 1;
                    }

                    Some(Event::Item(decoded))
                }
                Err(error) => {
                    has_error = true;

                    Some(Event::Error(error))
                }
            }
        });

        let (action, deferred_count) = self
            .exchange
            .store
            .streams()
            .deliver_outbound_response_items(id, &mut events, validates, defer);

        match action {
            ResponseAction::Ignore => {}
            ResponseAction::EnqueueSettlement => {
                for _ in 0..deferred_count {
                    self.transport.enqueue(Work::Settlement(id).into_token());
                }
            }
            ResponseAction::CheckError => {
                if has_error {
                    RequestCancellation::new(self.exchange)
                        .cancel_outbound(id, ErrorCode::Cancellation);
                }
            }
        }
    }

    fn find_outbound_target(&self, exchange_id: u32) -> Option<FrameTarget> {
        let (id, type_id, item_count) = self
            .exchange
            .store
            .streams()
            .outbound_frame_target(exchange_id)?;

        Some(FrameTarget {
            id,
            type_id,
            requirements: RequestSender::<P, D>::find_outbound_requirements(type_id),
            item_count,
        })
    }
}
