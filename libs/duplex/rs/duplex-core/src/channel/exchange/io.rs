use std::rc::Weak;
use std::task::{Context, Poll};

use crate::channel::message::Event;
use crate::codec::Payload;
use crate::definition::ErrorCode;
use crate::error::Error;
use crate::frame::Rejection;
use crate::keys::EntryId;
use crate::protocol::MessageSegment;

pub(crate) trait ItemSource {
    fn write_next(
        &mut self,
        write: &mut dyn FnMut(&dyn Payload) -> Result<(), Error>,
    ) -> Option<Result<(), Error>>;
}

pub(crate) trait ChannelIo {
    fn release(&self, id: EntryId);
    fn release_input(&self, id: EntryId);
    fn release_output(&self, id: EntryId);
    fn poll_outcome(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Event>;
    fn cancel_message(&self, id: EntryId);
    fn poll_event(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Event>;
    fn poll_stream_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>>;

    fn poll_response_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>>;

    fn poll_available(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Result<(), Error>>;
    fn poll_open(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Result<(), Error>>;
    fn fail_input(&self, id: EntryId, rejection: Rejection);
    fn write_stream(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error>;

    fn write_items(&self, id: EntryId, items: &mut dyn ItemSource) -> Result<(), Error>;
    fn respond(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error>;

    fn settle(&self, id: EntryId, segment: MessageSegment, value: &dyn Payload);
    fn reject(&self, id: EntryId, rejection: Rejection);
    fn is_complete(&self, id: EntryId) -> bool;
}

pub(crate) enum Release {
    Message,
    Input,
    Output,
}

pub(crate) struct MessageRef {
    channel: Weak<dyn ChannelIo>,
    pub(crate) id: EntryId,
    releases: Option<Release>,
}

impl MessageRef {
    /// Requires an already-incremented message reference count.
    pub(crate) fn new(channel: Weak<dyn ChannelIo>, id: EntryId, releases: Release) -> Self {
        Self {
            channel,
            id,
            releases: Some(releases),
        }
    }

    pub(crate) fn release(&mut self) {
        self.releases = None;
    }

    pub(crate) fn poll<T>(
        &self,
        poll: impl FnOnce(&dyn ChannelIo, EntryId) -> Poll<T>,
        on_error: impl FnOnce(Error) -> T,
    ) -> Poll<T> {
        match self.channel.upgrade() {
            Some(channel) => poll(&*channel, self.id),
            None => Poll::Ready(on_error(Error::ChannelEnd(ErrorCode::ClosedChannel))),
        }
    }

    pub(crate) fn run(&self, act: impl FnOnce(&dyn ChannelIo, EntryId)) {
        if let Some(channel) = self.channel.upgrade() {
            act(&*channel, self.id);
        }
    }

    pub(crate) fn try_run<T>(
        &self,
        act: impl FnOnce(&dyn ChannelIo, EntryId) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let channel = self
            .channel
            .upgrade()
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        act(&*channel, self.id)
    }

    pub(crate) fn query(
        &self,
        query: impl FnOnce(&dyn ChannelIo, EntryId) -> bool,
    ) -> Option<bool> {
        self.channel
            .upgrade()
            .map(|channel| query(&*channel, self.id))
    }
}

impl Drop for MessageRef {
    fn drop(&mut self) {
        let Some(releases) = &self.releases else {
            return;
        };

        self.run(|channel, id| match releases {
            Release::Message => channel.release(id),
            Release::Input => channel.release_input(id),
            Release::Output => channel.release_output(id),
        });
    }
}

pub struct OutgoingExchange {
    pub(crate) channel: Weak<dyn ChannelIo>,
    pub(crate) message: EntryId,
}

pub struct IncomingExchange {
    pub(crate) channel: Weak<dyn ChannelIo>,
    pub(crate) message: EntryId,
}
