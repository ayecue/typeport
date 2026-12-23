use std::rc::Weak;
use std::task::{Context, Poll, ready};

use typecast_core::Codec;
use typedef_core::Validation;

use super::SendOptions;
use super::exchange::{ItemSource, OutgoingExchange};
use super::message::{
    Event, Flow, INITIAL_CREDIT, MESSAGE_STREAM, Message, OutboundState, PendingBody,
    ReceiveWindow, StreamPair,
};
use super::state::{ChannelState, FrameOptions};
use crate::codec::{MessagePayload, OutboundMessage, Payload};
use crate::connection_id::ConnectionId;
use crate::definition::{ErrorCode, Requirement, Violation};
use crate::driver::Driver;
use crate::error::Error;
use crate::keys::{EntryId, Work};
use crate::migration::{MessageWrite, MessageWriteBody, SegmentWrite, Session};
use crate::protocol::{Exchange, MessageRequirementTable, MessageSegment, Peer};
use crate::transport::TransportState;

type HandleOf<M> = <<M as crate::protocol::Message>::Exchange as Exchange>::Handle;

struct OutputTarget {
    exchange_id: u32,
    type_id: u32,
    connection: ConnectionId,
    requirements: &'static MessageRequirementTable,
    item_count: u32,
}

impl<P: Peer, D: Driver> ChannelState<P, D> {
    pub(crate) fn send<C: Codec, M: OutboundMessage<C> + crate::protocol::Message<Sender = P>>(
        &self,
        body: &M,
        options: SendOptions,
    ) -> Result<HandleOf<M>, Error> {
        let payload = MessagePayload::<M, C>::new(body);
        let bundle = options.bundle.unwrap_or(self.settings.bundle);

        if self.settings.validates {
            body.validate(&Validation::Any)?;
        }

        let route = self.active_target()?;

        if let Some((connection, session)) = &route
            && self.messages.borrow().queued_count() > 0
            && !self.flush_queue(*connection, session)
        {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        if !M::Exchange::HAS_RESPONSE {
            match route {
                Some((connection, session)) => {
                    let limit = self.limit_of(M::REQUIREMENTS);
                    let message = MessageWrite {
                        type_id: M::ID,
                        id: None,
                        since: M::SINCE,
                        body: MessageWriteBody::Value(&payload),
                    };

                    self.write_frame(bundle, Some(connection), session.minor(), |frames| {
                        frames.set_limit(limit);

                        session.write_message(frames, &message)
                    })?;
                }
                None => {
                    let notification_body = self.encode_body::<C, M>(body, bundle)?;
                    let message = Message::new(M::ID, Flow::Notification(notification_body), None);
                    let mut messages = self.messages.borrow_mut();
                    let id = messages.insert(message);

                    messages.queue(id);
                }
            }

            return Ok(M::create_handle(None));
        }

        let limit = self.settings.limits.pending_items;

        if route.is_none() && self.messages.borrow().outbound_count() >= limit {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        let initial_state = match &route {
            Some(_) => OutboundState::Dispatch(None),
            None => OutboundState::Queue(self.encode_body::<C, M>(body, bundle)?, None),
        };
        let input = M::Exchange::HAS_RESPONSE_STREAM
            .then(|| ReceiveWindow::new(self.settings.window, M::REQUIREMENTS.response_item_size));
        let output = M::Exchange::HAS_MESSAGE_STREAM.then_some(0);
        let streams = StreamPair::create(M::ID, input, output);
        let mut message = Message::new(M::ID, Flow::Outbound(initial_state), streams);

        message.refs = M::Exchange::SENT_REFS;

        let (id, exchange_id) = {
            let mut messages = self.messages.borrow_mut();
            let ids = messages
                .send(limit, message)
                .ok_or(Error::Rejection(ErrorCode::Overload))?;

            if route.is_none() {
                messages.queue(ids.0);
            }

            ids
        };

        if let Some((connection, session)) = route {
            let message = MessageWrite {
                type_id: M::ID,
                id: Some(exchange_id),
                since: M::SINCE,
                body: MessageWriteBody::Value(&payload),
            };
            let limit = self.limit_of(M::REQUIREMENTS);
            let frame_options = FrameOptions {
                connection,
                bundle,
                minor: session.minor(),
                is_exchange_start: true,
            };

            if let Err(error) = self.write_message_frame(id, &frame_options, |frames| {
                frames.set_limit(limit);

                session.write_message(frames, &message)
            }) {
                let mut messages = self.messages.borrow_mut();

                messages.release_from_outbound(id);
                messages.remove(id);

                return Err(error);
            }
        }

        Ok(M::create_handle(Some(OutgoingExchange {
            channel: self.exchange_channel(),
            message: id,
        })))
    }

    fn encode_body<C: Codec, M: OutboundMessage<C>>(
        &self,
        body: &M,
        bundle: super::Bundle,
    ) -> Result<PendingBody, Error> {
        if self.messages.borrow().queued_count() >= self.settings.limits.queued_items {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        let bytes = body.encode_body()?;

        if bytes.len() > self.limit_of(M::REQUIREMENTS) {
            return Err(Error::Invalid(Violation {
                path: Vec::new(),
                requirement: Requirement::Limit,
            }));
        }

        Ok(PendingBody {
            body: bytes,
            since: M::SINCE,
            transcode: M::transcode,
            bundle,
        })
    }

    pub(crate) fn handle_dispatch(&self, id: EntryId) {
        let reads = {
            let mut messages = self.messages.borrow_mut();
            let Some(message) = messages.get_mut(id) else {
                return;
            };
            let Flow::Outbound(outbound) = &mut message.flow else {
                return;
            };

            if !outbound.finish_dispatch() {
                return;
            }

            if let Some(output) = message.output_mut() {
                output.grant(INITIAL_CREDIT);
            }

            message.input_mut().is_some()
        };

        if reads {
            self.start_input(id);
        }
    }

    /// Returns false if messages remain because the bytes awaiting transmission reached their limit.
    pub(crate) fn flush_queue(&self, connection: ConnectionId, session: &Session) -> bool {
        let Some(transport) = self.transport.upgrade() else {
            return true;
        };

        while self.messages.borrow().queued_count() > 0 {
            if !transport.has_capacity() {
                self.schedule_queue_retry(&transport);

                return false;
            }

            let next = self.messages.borrow_mut().dequeue();
            let Some((id, type_id, exchange_id, pending_body)) = next else {
                break;
            };
            let write = MessageWrite {
                type_id,
                id: exchange_id,
                since: pending_body.since,
                body: MessageWriteBody::PendingBody(&pending_body, Self::NEWEST_MINOR),
            };

            if exchange_id.is_none() {
                let _ = self.write_frame(
                    pending_body.bundle,
                    Some(connection),
                    session.minor(),
                    |frames| session.write_message(frames, &write),
                );

                continue;
            }

            let frame_options = FrameOptions {
                connection,
                bundle: pending_body.bundle,
                minor: session.minor(),
                is_exchange_start: true,
            };

            if let Err(error) = self.write_message_frame(id, &frame_options, |frames| {
                session.write_message(frames, &write)
            }) {
                let mut messages = self.messages.borrow_mut();

                messages.release_from_outbound(id);
                if let Some(message) = messages.get_mut(id) {
                    message.fail_stream_and_emit(&error, false);
                }

                messages.try_remove(id);
            }
        }

        self.queue_retry.take();

        true
    }

    fn schedule_queue_retry(&self, transport: &TransportState<D>) {
        if self.queue_retry.borrow().is_some() {
            return;
        }

        let this = Weak::clone(&self.this);
        let timer = transport.schedule_capacity_retry(move || {
            let Some(channel) = this.upgrade() else {
                return;
            };

            channel.queue_retry.take();
            if let Ok(Some((connection, session))) = channel.active_target() {
                channel.flush_queue(connection, &session);
            }
        });

        self.queue_retry.replace(Some(timer));
    }

    pub(crate) fn release_on_settle(&self, id: EntryId, event: Event, stream_error: &Error) {
        if !self.has_queued_work() {
            self.messages
                .borrow_mut()
                .handle_event(id, event, stream_error);

            return;
        }

        if self
            .messages
            .borrow_mut()
            .receive_response(id, event, stream_error)
        {
            self.enqueue(Work::Settlement(id));
        }
    }

    pub(crate) fn cancel_outbound(&self, id: EntryId, code: ErrorCode) {
        let error = Error::Rejection(code);
        let state = self
            .messages
            .borrow()
            .get(id)
            .map(|message| match message.flow {
                Flow::Outbound(OutboundState::Queue(..)) => Some(false),
                Flow::Outbound(OutboundState::Dispatch(_) | OutboundState::Response(_)) => {
                    Some(true)
                }
                _ => None,
            });
        let Some(Some(in_flight)) = state else {
            return;
        };
        let route = if in_flight {
            self.active_target().ok().flatten()
        } else {
            None
        };
        let exchange_id = {
            let mut messages = self.messages.borrow_mut();
            let Some(message) = messages.get_mut(id) else {
                return;
            };

            message.fail_stream_and_emit(&error, route.is_some());

            let exchange_id = message.exchange_id;

            if !in_flight {
                messages.decrease_queue();
            }

            if route.is_none() {
                messages.release_from_outbound(id);
                messages.try_remove(id);
            }

            exchange_id
        };

        if let Some((connection, session)) = route {
            let frame_options = FrameOptions {
                connection,
                bundle: self.settings.bundle,
                minor: session.minor(),
                is_exchange_start: false,
            };
            let _ = self.write_message_frame(id, &frame_options, |frames| {
                frames.write_cancel(exchange_id)
            });
        }
    }

    fn acquire_output_target(
        &self,
        id: EntryId,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(OutputTarget, Session), Error>> {
        let target = {
            let mut messages = self.messages.borrow_mut();
            let message = messages
                .get_mut(id)
                .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

            if let Some(context) = context {
                let output = message
                    .output_mut()
                    .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

                ready!(output.poll_take(context))?;
            }

            match message.flow {
                Flow::Outbound(OutboundState::Dispatch(_) | OutboundState::Response(_)) => {}
                Flow::Outbound(OutboundState::Cancellation(_)) => {
                    return Poll::Ready(Err(Error::Rejection(ErrorCode::Cancellation)));
                }
                _ => return Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ClosedChannel))),
            }

            (
                message.exchange_id,
                message.type_id,
                Self::find_outbound_requirements(message.type_id),
                message.count_items(MESSAGE_STREAM),
            )
        };
        let Some((connection, session)) = self.active_target()? else {
            return Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)));
        };
        let (exchange_id, type_id, requirements, item_count) = target;

        Poll::Ready(Ok((
            OutputTarget {
                exchange_id,
                type_id,
                connection,
                requirements,
                item_count,
            },
            session,
        )))
    }

    pub(crate) fn write_message_stream(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        match self.write_stream_segment(id, segment, value, None) {
            Poll::Ready(result) => result,
            Poll::Pending => unreachable!("only taking credit waits"),
        }
    }

    pub(crate) fn write_message_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        self.write_stream_segment(id, MessageSegment::MessageItem, value, Some(context))
    }

    fn write_stream_segment(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(), Error>> {
        let (target, session) = ready!(self.acquire_output_target(id, context))?;

        self.validate_segment(target.requirements, segment, value, target.item_count)?;

        let write = SegmentWrite {
            segment,
            id: target.exchange_id,
            type_id: target.type_id,
            value,
        };
        let limit = self.limit_of(target.requirements);
        let frame_options = FrameOptions {
            connection: target.connection,
            bundle: self.settings.bundle,
            minor: session.minor(),
            is_exchange_start: false,
        };
        let result = self.write_message_frame(id, &frame_options, |frames| {
            frames.set_limit(limit);

            session.write_segment(frames, &write)
        });

        match &result {
            Ok(()) if segment == MessageSegment::MessageItem => {
                if let Some(message) = self.messages.borrow_mut().get_mut(id) {
                    message.count_item(MESSAGE_STREAM);
                }
            }
            Err(Error::Invalid(_)) | Ok(()) => {}
            Err(_) => self.cancel_outbound(id, ErrorCode::Cancellation),
        }

        Poll::Ready(result)
    }

    pub(crate) fn write_message_items(
        &self,
        id: EntryId,
        items: &mut dyn ItemSource,
    ) -> Result<(), Error> {
        let (target, session) = match self.acquire_output_target(id, None) {
            Poll::Ready(target) => target?,
            Poll::Pending => unreachable!("only taking credit waits"),
        };
        let mut credit = self.take_all_credit(id)?;
        let segment = MessageSegment::MessageItem;
        let limit = self.limit_of(target.requirements);
        let frame_options = FrameOptions {
            connection: target.connection,
            bundle: self.settings.bundle,
            minor: session.minor(),
            is_exchange_start: false,
        };
        let mut item_count = target.item_count;
        let mut result = Ok(());

        while credit > 0 {
            let next = items.write_next(&mut |value| {
                self.validate_segment(target.requirements, segment, value, item_count)?;

                let write = SegmentWrite {
                    segment,
                    id: target.exchange_id,
                    type_id: target.type_id,
                    value,
                };

                self.write_message_frame(id, &frame_options, |frames| {
                    frames.set_limit(limit);

                    session.write_segment(frames, &write)
                })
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

        if let Some(streams) = self
            .messages
            .borrow_mut()
            .get_mut(id)
            .and_then(|message| message.streams.as_mut())
        {
            if let Some(output) = &mut streams.output {
                output.release(credit);
            }

            streams.items[MESSAGE_STREAM] = item_count;
        }

        if let Err(error) = &result
            && !matches!(error, Error::Invalid(_))
        {
            self.cancel_outbound(id, ErrorCode::Cancellation);
        }

        result
    }

    pub(crate) fn take_all_credit(&self, id: EntryId) -> Result<u32, Error> {
        self.messages
            .borrow_mut()
            .get_mut(id)
            .and_then(Message::output_mut)
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?
            .take_all()
    }
}
