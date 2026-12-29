use duplex_core::Peer;
use duplex_core::definition::FrameKind;
use duplex_transport::Driver;
use duplex_transport::frame::{MessageSegment, Rejection};
use typecast_binary::BinaryReader;

use super::SegmentInput;
use super::target::FrameTarget;
use crate::channel::output::{RejectionSender, ResponseSender};
use crate::channel::session::Session;
use crate::codec::Body;
use crate::exchange::Event;

impl<'a, P: Peer, D: Driver> SegmentInput<'a, P, D> {
    pub(in crate::channel) fn receive_message_stream(
        &self,
        session: &Session,
        segment: MessageSegment,
        exchange_id: u32,
        body: Body,
    ) {
        if segment == MessageSegment::MessageEnd {
            self.exchange
                .output
                .exchange_frames()
                .discard_credit(FrameKind::MessageCredit, exchange_id);
        }

        let Some(FrameTarget {
            id,
            type_id,
            requirements,
            item_count,
        }) = self.find_input_target(exchange_id)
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

        let count_item =
            self.validates_input() && payload.is_ok() && segment == MessageSegment::MessageItem;
        let (event, rejection) = match payload {
            Ok(body) if segment == MessageSegment::MessageEnd => (Event::End(body), None),
            Ok(body) => (Event::Item(body), None),
            Err(error) => {
                let rejection = Rejection::from_error(&error);

                (Event::Error(error), Some(rejection))
            }
        };

        if !self
            .exchange
            .store
            .streams()
            .push_inbound_stream_event(id, event, count_item)
        {
            return;
        }

        if let Some(rejection) = rejection {
            RejectionSender::new(self.exchange, self.close_on_overload)
                .reject_inbound(id, rejection);
        }
    }

    pub(in crate::channel) fn receive_message_items(
        &self,
        session: &Session,
        exchange_id: u32,
        count: u16,
        body: &Body,
    ) {
        let segment = MessageSegment::MessageItem;
        let validates = self.validates_input();
        let Some(FrameTarget {
            id,
            type_id,
            requirements,
            mut item_count,
        }) = self.find_input_target(exchange_id)
        else {
            return;
        };

        if !validates && !session.has_codec() {
            let mut reader = BinaryReader::new(body.bytes());
            let mut events = (0..count).map(|_| {
                let len = reader.read_length().expect("validated packed item length");
                let start = reader.position();
                let _ = reader.take(len).expect("validated packed item body");

                Event::Item(body.slice(start..start + len))
            });

            self.exchange
                .store
                .streams()
                .push_inbound_stream_items(id, &mut events, false);

            return;
        }

        let mut reader = BinaryReader::new(body.bytes());
        let mut remaining = count;
        let mut rejection = None;
        let mut events = std::iter::from_fn(|| {
            if remaining == 0 || rejection.is_some() {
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
                    rejection = Some(Rejection::from_error(&error));

                    Some(Event::Error(error))
                }
            }
        });

        if !self
            .exchange
            .store
            .streams()
            .push_inbound_stream_items(id, &mut events, validates)
        {
            return;
        }

        if let Some(rejection) = rejection {
            RejectionSender::new(self.exchange, self.close_on_overload)
                .reject_inbound(id, rejection);
        }
    }

    fn find_input_target(&self, exchange_id: u32) -> Option<FrameTarget> {
        let (id, remote_type_id, type_id, item_count) = self
            .exchange
            .store
            .streams()
            .inbound_stream_target(exchange_id, |id, type_id| {
                self.exchange.record_activity(id, type_id)
            })?;

        Some(FrameTarget {
            id,
            type_id: remote_type_id,
            requirements: ResponseSender::<P, D>::find_inbound_requirements(type_id),
            item_count,
        })
    }
}
