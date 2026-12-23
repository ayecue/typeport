use std::task::{Context, Poll};

use super::deferral::DeferrableFrame;
use super::exchange::{ChannelIo, ItemSource};
use super::message::{Event, Flow, Message, OutboundState, OutputHandle};
use super::state::ChannelState;
use crate::codec::Payload;
use crate::definition::{ErrorCode, FrameKind};
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::Rejection;
use crate::keys::EntryId;
use crate::protocol::{MessageSegment, Peer};

impl Error {
    fn create_channel_end() -> Self {
        Self::ChannelEnd(ErrorCode::ClosedChannel)
    }
}

impl<P: Peer, D: Driver> ChannelState<P, D> {
    fn poll_output(
        &self,
        id: EntryId,
        poll: impl FnOnce(&mut OutputHandle) -> Poll<Result<(), Error>>,
    ) -> Poll<Result<(), Error>> {
        match self
            .messages
            .borrow_mut()
            .get_mut(id)
            .and_then(Message::output_mut)
        {
            Some(output) => poll(output),
            None => Poll::Ready(Err(Error::create_channel_end())),
        }
    }

    pub(crate) fn start_input(&self, id: EntryId) {
        let grant = self
            .messages
            .borrow_mut()
            .get_mut(id)
            .and_then(Message::input_mut)
            .and_then(|input| Some((input.start()?, input.is_complete())));
        let Some((count, is_complete)) = grant else {
            return;
        };

        self.write_credit(id, count);
        if is_complete {
            self.discard_deferred_credit(id, FrameKind::MessageCredit);
        }
    }

    fn write_credit(&self, id: EntryId, count: u32) {
        let target = {
            let messages = self.messages.borrow();
            let Some(message) = messages.get(id) else {
                return;
            };

            match message.flow {
                Flow::Outbound(OutboundState::Response(_)) => self
                    .current_connection()
                    .map(|connection| (FrameKind::ResponseCredit, connection, message.exchange_id)),
                _ => message
                    .connection()
                    .map(|connection| (FrameKind::MessageCredit, connection, message.exchange_id)),
            }
        };
        let Some((kind, connection, exchange_id)) = target else {
            return;
        };

        self.write_or_defer(
            connection,
            DeferrableFrame::Credit {
                kind,
                exchange_id,
                count,
            },
        );
    }

    pub(super) fn discard_deferred_credit(&self, id: EntryId, kind: FrameKind) {
        if let Some(message) = self.messages.borrow().get(id) {
            self.deferred_frames
                .borrow_mut()
                .discard_credit(kind, message.exchange_id);
        }
    }

    fn is_outbound(&self, id: EntryId) -> Option<bool> {
        let messages = self.messages.borrow();
        let message = messages.get(id)?;

        Some(message.is_outbound())
    }
}

impl<P: Peer, D: Driver> ChannelIo for ChannelState<P, D> {
    fn release(&self, id: EntryId) {
        self.messages.borrow_mut().release(id);
    }

    fn release_input(&self, id: EntryId) {
        let mut messages = self.messages.borrow_mut();

        if let Some(streams) = messages
            .get_mut(id)
            .and_then(|message| message.streams.as_mut())
        {
            streams.input = None;
        }

        messages.release(id);
    }

    fn release_output(&self, id: EntryId) {
        let mut messages = self.messages.borrow_mut();

        if let Some(streams) = messages
            .get_mut(id)
            .and_then(|message| message.streams.as_mut())
        {
            streams.output = None;
        }

        messages.release(id);
    }

    fn poll_outcome(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Event> {
        self.messages.borrow_mut().poll_outcome(id, context)
    }

    fn cancel_message(&self, id: EntryId) {
        self.cancel_outbound(id, ErrorCode::Cancellation);
    }

    fn poll_event(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Event> {
        let (event, credit) = {
            let mut messages = self.messages.borrow_mut();
            let Some(input) = messages.get_mut(id).and_then(Message::input_mut) else {
                return Poll::Ready(Event::Error(Error::create_channel_end()));
            };
            let Poll::Ready(event) = input.poll(context) else {
                return Poll::Pending;
            };
            let credit = match event {
                Event::Item(_) => input.consume_item(),
                _ => None,
            };

            (event, credit)
        };

        if let Some(count) = credit {
            self.write_credit(id, count);
        }

        Poll::Ready(event)
    }

    fn poll_stream_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        self.write_message_item(id, value, context)
    }

    fn poll_response_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        self.write_response_item(id, value, context)
    }

    fn poll_available(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        self.poll_output(id, |output| output.poll_available(context))
    }

    fn poll_open(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        self.poll_output(id, |output| output.poll_open(context))
    }

    fn fail_input(&self, id: EntryId, rejection: Rejection) {
        match self.is_outbound(id) {
            Some(true) => self.cancel_outbound(id, ErrorCode::Cancellation),
            Some(false) => self.reject_inbound(id, rejection),
            _ => {}
        }
    }

    fn write_stream(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        self.write_message_stream(id, segment, value)
    }

    fn write_items(&self, id: EntryId, items: &mut dyn ItemSource) -> Result<(), Error> {
        match self.is_outbound(id) {
            Some(true) => self.write_message_items(id, items),
            Some(false) => self.write_response_items(id, items),
            _ => Err(Error::create_channel_end()),
        }
    }

    fn respond(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        self.write_response(id, segment, value)
    }

    fn settle(&self, id: EntryId, segment: MessageSegment, value: &dyn Payload) {
        let _ = self.write_response_and_release(id, segment, value, true);
    }

    fn reject(&self, id: EntryId, rejection: Rejection) {
        self.reject_inbound(id, rejection);
        self.messages.borrow_mut().release(id);
    }

    fn is_complete(&self, id: EntryId) -> bool {
        !self
            .messages
            .borrow()
            .get(id)
            .is_some_and(Message::is_active)
    }
}
