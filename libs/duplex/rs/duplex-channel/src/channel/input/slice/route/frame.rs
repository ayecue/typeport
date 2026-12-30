use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, Peer};
use duplex_transport::Driver;
use duplex_transport::endpoint::FragmentMark;
use duplex_transport::frame::Frame;

use crate::channel::dispatch::SettlementDispatch;
use crate::channel::input::slice::SliceInput;
use crate::codec::{Body, BodyBuffer};
use crate::exchange::Event;

impl<P: Peer, D: Driver> SliceInput<'_, P, D> {
    pub(in crate::channel::input::slice) fn route(
        &self,
        connection: Option<ConnectionId>,
        core: u8,
        frame: Frame,
        batch: &BodyBuffer,
        active: &mut bool,
        mark: Option<FragmentMark>,
    ) {
        if let Frame::Control(control) = frame {
            *active = false;
            self.handle_control(*control, connection, core);

            return;
        }

        if self.input.controls.is_closing() || self.input.controls.is_retiring() {
            return;
        }

        let Some((connection, session)) = connection.and_then(|connection| {
            self.exchange
                .lifecycle
                .find_session(connection)
                .map(|session| (connection, session))
        }) else {
            return;
        };

        if !std::mem::replace(active, true) {
            (self.callbacks.record_activity)();
            if self.transport.reason().is_some() || !self.exchange.lifecycle.is_current(connection)
            {
                return;
            }
        }

        let body = |range| Body::new(batch.clone(), range, session.minor());

        match frame {
            Frame::Message {
                type_id,
                id,
                body: range,
            } => self.receive_message(connection, &session, type_id, id, body(range), mark),
            Frame::Segment {
                segment,
                id,
                body: range,
            } if segment.is_response() => {
                self.segment_input()
                    .receive_response(&session, segment, id, body(range));
            }
            Frame::Segment {
                segment,
                id,
                body: range,
            } => {
                self.segment_input()
                    .receive_message_stream(&session, segment, id, body(range));
            }
            Frame::Items {
                for_message: false,
                id,
                count,
                body: range,
            } => {
                self.segment_input()
                    .receive_response_items(&session, id, count, &body(range));
            }
            Frame::Items {
                for_message: true,
                id,
                count,
                body: range,
            } => {
                self.segment_input()
                    .receive_message_items(&session, id, count, &body(range));
            }
            Frame::Rejection { id, rejection } => {
                if let Some(id) = self.exchange.store.find_response_target(id) {
                    let error = rejection.error();

                    SettlementDispatch::new(self.exchange).release_on_settle(
                        self.transport,
                        id,
                        Event::Error(error.clone()),
                        &error,
                    );
                }
            }
            Frame::Credit {
                for_message,
                id,
                count,
            } => {
                self.exchange
                    .store
                    .streams()
                    .grant_credit(for_message, id, count, |id| {
                        self.exchange
                            .resume_timeout(id, self.callbacks.schedule_deadline);
                    });
            }
            Frame::Cancel { id } => {
                if let Some(id) = self.exchange.store.find_inbound_id(id) {
                    self.rejection_sender()
                        .reject_inbound(id, ErrorCode::Cancellation);
                }
            }
            Frame::Control(_) | Frame::Fragment { .. } => {}
        }
    }
}
