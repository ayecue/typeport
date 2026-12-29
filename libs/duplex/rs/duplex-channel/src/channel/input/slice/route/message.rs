use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, Peer};
use duplex_transport::Driver;
use duplex_transport::endpoint::FragmentMark;
use duplex_transport::frame::MessageSegment;

use crate::channel::dispatch::DeadlineTimer;
use crate::channel::input::slice::SliceInput;
use crate::channel::output::{DeferrableFrame, ResponseSender};
use crate::channel::router::StreamMode;
use crate::channel::session::Session;
use crate::codec::Body;
use crate::endpoint::InterceptOutcome;
use crate::exchange::{
    Arrival, Entry, Flow, INITIAL_CREDIT, InboundState, Notification, ReceiveWindow, StreamPair,
};
use crate::keys::work::Work;

impl<P: Peer, D: Driver> SliceInput<'_, P, D> {
    pub(in crate::channel::input::slice) fn receive_message(
        &self,
        connection: ConnectionId,
        session: &Session,
        remote_type_id: u32,
        exchange_id: Option<u32>,
        body: Body,
        mark: Option<FragmentMark>,
    ) {
        if session.has_codec()
            && self.try_intercept_message(connection, session, remote_type_id, exchange_id, &body)
        {
            return;
        }

        let (type_id, body) = match session.read_message(remote_type_id, body) {
            Ok(message) => message,
            Err(code) => {
                if let Some(exchange_id) = exchange_id
                    && self.exchange.store.find_inbound_id(exchange_id).is_none()
                {
                    self.rejection_sender()
                        .write_rejection(connection, exchange_id, code);
                }

                return;
            }
        };
        let Some(exchange_id) = exchange_id else {
            if !self.handlers.handles_notification(type_id) {
                return;
            }

            let requirements = ResponseSender::<P, D>::find_inbound_requirements(type_id);
            let Some(id) = self.exchange.store.accept_notification(
                self.exchange.settings.limits.incoming_items,
                Notification {
                    type_id,
                    connection,
                    limit: requirements.limit,
                    body,
                },
            ) else {
                (self.callbacks.close)(ErrorCode::Overload);

                return;
            };

            let work = Work::Notification(id).into_token();

            if let Some(mark) = mark {
                self.transport.enqueue_at_mark(mark, work);
            } else {
                self.transport.enqueue(work);
            }

            return;
        };
        let route = self.handlers.find_message(type_id);
        let streams = route.and_then(|route| {
            let input = match route.stream_mode {
                StreamMode::Items { max_size } => {
                    Some(ReceiveWindow::new(self.exchange.settings.window, max_size))
                }
                StreamMode::No => None,
            };
            let output = route.has_response.then_some(INITIAL_CREDIT);

            StreamPair::create(remote_type_id, input, output)
        });
        let deadline = DeadlineTimer::<D>::compute_deadline::<P>(
            self.exchange.transport,
            self.exchange.settings,
            type_id,
        );
        let ready = InboundState::Ready {
            connection,
            body,
            deadline,
        };
        let inbound = Entry::new(type_id, Flow::Inbound(ready), streams);
        let arrival = self.exchange.store.accept_request(
            exchange_id,
            self.exchange.settings.limits.incoming_items,
            inbound,
        );
        let id = match arrival {
            Arrival::New(id) => id,
            Arrival::Full => {
                self.rejection_sender().write_rejection(
                    connection,
                    exchange_id,
                    ErrorCode::Overload,
                );

                return;
            }
            Arrival::Duplicate => return,
        };

        if let Some(deadline) = deadline {
            (self.callbacks.schedule_deadline)(deadline);
        }

        self.transport.enqueue(Work::Message(id).into_token());
    }

    #[cold]
    #[inline(never)]
    fn try_intercept_message(
        &self,
        connection: ConnectionId,
        session: &Session,
        remote_type_id: u32,
        exchange_id: Option<u32>,
        body: &Body,
    ) -> bool {
        match session.intercept_message(remote_type_id, body) {
            InterceptOutcome::Pass => false,
            InterceptOutcome::Handled => true,
            InterceptOutcome::Reject(code) => {
                if let Some(exchange_id) = exchange_id
                    && self.exchange.store.find_inbound_id(exchange_id).is_none()
                {
                    self.rejection_sender()
                        .write_rejection(connection, exchange_id, code);
                }

                true
            }
            InterceptOutcome::RespondEnd(payload) => {
                if let Some(exchange_id) = exchange_id {
                    self.write_intercepted_segment(
                        connection,
                        MessageSegment::ResponseEnd,
                        exchange_id,
                        payload,
                    );
                }

                true
            }
            InterceptOutcome::RespondFailure(payload) => {
                if let Some(exchange_id) = exchange_id {
                    self.write_intercepted_segment(
                        connection,
                        MessageSegment::Failure,
                        exchange_id,
                        payload,
                    );
                }

                true
            }
            InterceptOutcome::RespondStream { start, items, end } => {
                if let Some(exchange_id) = exchange_id {
                    if let Some(start) = start {
                        self.write_intercepted_segment(
                            connection,
                            MessageSegment::ResponseStart,
                            exchange_id,
                            start,
                        );
                    }

                    for item in items {
                        self.write_intercepted_segment(
                            connection,
                            MessageSegment::ResponseItem,
                            exchange_id,
                            item,
                        );
                    }

                    self.write_intercepted_segment(
                        connection,
                        MessageSegment::ResponseEnd,
                        exchange_id,
                        end.unwrap_or_default(),
                    );
                }

                true
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn write_intercepted_segment(
        &self,
        connection: ConnectionId,
        segment: MessageSegment,
        exchange_id: u32,
        payload: Vec<u8>,
    ) {
        let within_limit = self.exchange.output.write_or_defer(
            &self.exchange,
            connection,
            DeferrableFrame::RawSegment {
                segment,
                exchange_id,
                payload,
            },
        );

        if !within_limit {
            (self.callbacks.close)(ErrorCode::Overload);
        }
    }
}
