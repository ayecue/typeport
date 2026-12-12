use std::task::{Context, Poll, ready};

use super::exchange::{IncomingExchange, ItemSource};
use super::message::RESPONSE_STREAM;
use super::state::{ChannelState, FrameOptions};
use crate::codec::Payload;
use crate::connection_id::ConnectionId;
use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::Rejection;
use crate::keys::EntryId;
use crate::migration::{SegmentWrite, Session};
use crate::protocol::{MessageRequirementTable, MessageSegment, Peer};

const NO_REFRESH: bool = false;

struct ResponseTarget {
    exchange_id: u32,
    type_id: u32,
    connection: ConnectionId,
    requirements: &'static MessageRequirementTable,
    item_count: u32,
}

impl<P: Peer, D: Driver> ChannelState<P, D> {
    /// Requires pre-counted message references.
    pub(crate) fn start_exchange(&self, id: EntryId, reads: bool) -> IncomingExchange {
        if reads {
            self.start_input(id);
        }

        IncomingExchange {
            channel: self.exchange_channel(),
            message: id,
        }
    }

    fn find_response_target(
        &self,
        id: EntryId,
        refresh: bool,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(ResponseTarget, Session), Error>> {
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

            if refresh {
                self.refresh_deadline_of(message);
            }

            ResponseTarget {
                exchange_id: message.exchange_id,
                type_id: message.type_id,
                connection: message
                    .connection()
                    .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?,
                requirements: Self::find_inbound_requirements(message.type_id),
                item_count: message.count_items(RESPONSE_STREAM),
            }
        };
        let session = self
            .find_session(target.connection)
            .ok_or(Error::ChannelEnd(ErrorCode::ConnectionLoss))?;

        Poll::Ready(Ok((target, session)))
    }

    fn create_frame_options(&self, target: &ResponseTarget, session: &Session) -> FrameOptions {
        FrameOptions {
            connection: target.connection,
            bundle: self.settings.bundle,
            minor: session.minor(),
            is_exchange_start: false,
        }
    }

    pub(crate) fn write_response(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        self.write_response_and_release(id, segment, value, false)
    }

    pub(crate) fn write_response_and_release(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
        release: bool,
    ) -> Result<(), Error> {
        match self.write_response_segment(id, segment, value, release, None) {
            Poll::Ready(result) => result,
            Poll::Pending => unreachable!("only taking credit waits"),
        }
    }

    pub(crate) fn write_response_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        self.write_response_segment(
            id,
            MessageSegment::ResponseItem,
            value,
            false,
            Some(context),
        )
    }

    fn write_response_segment(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
        release: bool,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(), Error>> {
        let ends = segment.is_response_end();
        let (target, session) = match ready!(self.find_response_target(id, !ends, context)) {
            Ok(target) => target,
            Err(error) => {
                if release {
                    self.messages.borrow_mut().release(id);
                }

                return Poll::Ready(Err(error));
            }
        };
        let write = SegmentWrite {
            segment,
            id: target.exchange_id,
            type_id: target.type_id,
            value,
        };
        let limit = self.limit_of(target.requirements);
        let frame_options = self.create_frame_options(&target, &session);
        let result = self
            .validate_segment(target.requirements, segment, value, target.item_count)
            .and_then(|()| {
                self.write_message_frame(id, &frame_options, |frames| {
                    frames.set_limit(limit);

                    session.write_segment(frames, &write)
                })
            });

        match &result {
            Ok(()) if ends => {
                self.try_finish(id, &Error::ChannelEnd(ErrorCode::ClosedChannel), release);

                return Poll::Ready(result);
            }
            Ok(()) if segment == MessageSegment::ResponseItem => {
                if let Some(message) = self.messages.borrow_mut().get_mut(id) {
                    message.count_item(RESPONSE_STREAM);
                }
            }
            Ok(()) => {}
            Err(error) => self.reject_inbound(id, Rejection::from_error(error)),
        }

        if release {
            self.messages.borrow_mut().release(id);
        }

        Poll::Ready(result)
    }

    pub(crate) fn write_response_items(
        &self,
        id: EntryId,
        items: &mut dyn ItemSource,
    ) -> Result<(), Error> {
        let (target, session) = match self.find_response_target(id, NO_REFRESH, None) {
            Poll::Ready(target) => target?,
            Poll::Pending => unreachable!("only taking credit waits"),
        };
        let mut credit = self.take_all_credit(id)?;
        let segment = MessageSegment::ResponseItem;
        let limit = self.limit_of(target.requirements);
        let frame_options = self.create_frame_options(&target, &session);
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

        if let Some(message) = self.messages.borrow_mut().get_mut(id) {
            if let Some(streams) = message.streams.as_mut() {
                if let Some(output) = &mut streams.output {
                    output.release(credit);
                }

                streams.items[RESPONSE_STREAM] = item_count;
            }

            if item_count > target.item_count {
                self.refresh_deadline_of(message);
            }
        }

        if let Err(error) = &result {
            self.reject_inbound(id, Rejection::from_error(error));
        }

        result
    }

    pub(crate) fn reject_inbound(&self, id: EntryId, rejection: impl Into<Rejection>) {
        let rejection = rejection.into();
        let error = rejection.error();
        let target = {
            let mut messages = self.messages.borrow_mut();
            let Some(message) = messages.get_mut(id).filter(|message| message.is_active()) else {
                return;
            };

            message.fail_stream(&error);

            message
                .connection()
                .map(|connection| (connection, message.exchange_id))
        };

        if let Some((connection, exchange_id)) = target
            && let Some(session) = self.find_session(connection)
        {
            let frame_options = FrameOptions {
                connection,
                bundle: self.settings.bundle,
                minor: session.minor(),
                is_exchange_start: false,
            };
            let _ = self.write_message_frame(id, &frame_options, |frames| {
                frames.write_rejection(exchange_id, &rejection)
            });
        }

        self.try_finish(id, &error, false);
    }

    fn try_finish(&self, id: EntryId, error: &Error, release: bool) {
        self.messages.borrow_mut().try_finish(id, error, release);
    }

    pub(crate) fn write_rejection(
        &self,
        connection: ConnectionId,
        exchange_id: u32,
        rejection: impl Into<Rejection>,
    ) {
        let Some(session) = self.find_session(connection) else {
            return;
        };
        let rejection = rejection.into();
        let _ = self.write_frame(
            self.settings.bundle,
            Some(connection),
            session.minor(),
            |frames| frames.write_rejection(exchange_id, &rejection),
        );
    }
}
