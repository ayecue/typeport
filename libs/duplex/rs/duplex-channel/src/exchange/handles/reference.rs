use std::future::poll_fn;
use std::rc::{Rc, Weak};
use std::task::{Context, Poll};

use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use super::wait::OutputWait;
use crate::exchange::io::{
    ExchangeInput, ExchangeIo, ExchangeLifetime, ExchangeOutput, ResponseOutput,
};
use crate::keys::EntryId;

pub(in crate::exchange::handles) enum Release {
    Message,
    Input,
    Output,
}

pub(in crate::exchange::handles) struct ExchangeRef {
    channel: Weak<dyn ExchangeIo>,
    id: EntryId,
    releases: Option<Release>,
}

impl ExchangeRef {
    /// Requires an already-incremented message reference count.
    pub(in crate::exchange::handles) fn new(
        channel: Weak<dyn ExchangeIo>,
        id: EntryId,
        releases: Release,
    ) -> Self {
        Self {
            channel,
            id,
            releases: Some(releases),
        }
    }

    pub(in crate::exchange::handles) fn id(&self) -> EntryId {
        self.id
    }

    pub(in crate::exchange::handles) fn upgrade(&self) -> Option<Rc<dyn ExchangeIo>> {
        self.channel.upgrade()
    }

    pub(in crate::exchange::handles) fn disarm_release(&mut self) {
        self.releases = None;
    }

    pub(in crate::exchange::handles) fn poll_input<T>(
        &self,
        poll: impl FnOnce(&dyn ExchangeInput, EntryId) -> Poll<T>,
        on_error: impl FnOnce(Error) -> T,
    ) -> Poll<T> {
        match self.channel.upgrade() {
            Some(channel) => poll(&*channel, self.id),
            None => Poll::Ready(on_error(Error::ChannelEnd(ErrorCode::ClosedChannel))),
        }
    }

    pub(in crate::exchange::handles) fn poll_output<T>(
        &self,
        poll: impl FnOnce(&dyn ExchangeOutput, EntryId) -> Poll<T>,
        on_error: impl FnOnce(Error) -> T,
    ) -> Poll<T> {
        match self.channel.upgrade() {
            Some(channel) => poll(&*channel, self.id),
            None => Poll::Ready(on_error(Error::ChannelEnd(ErrorCode::ClosedChannel))),
        }
    }

    pub(in crate::exchange::handles) fn poll_response<T>(
        &self,
        poll: impl FnOnce(&dyn ResponseOutput, EntryId) -> Poll<T>,
        on_error: impl FnOnce(Error) -> T,
    ) -> Poll<T> {
        match self.channel.upgrade() {
            Some(channel) => poll(&*channel, self.id),
            None => Poll::Ready(on_error(Error::ChannelEnd(ErrorCode::ClosedChannel))),
        }
    }

    pub(in crate::exchange::handles) fn run_lifetime(
        &self,
        act: impl FnOnce(&dyn ExchangeLifetime, EntryId),
    ) {
        if let Some(channel) = self.channel.upgrade() {
            act(&*channel, self.id);
        }
    }

    pub(in crate::exchange::handles) fn run_input(
        &self,
        act: impl FnOnce(&dyn ExchangeInput, EntryId),
    ) {
        if let Some(channel) = self.channel.upgrade() {
            act(&*channel, self.id);
        }
    }

    pub(in crate::exchange::handles) fn run_output(
        &self,
        act: impl FnOnce(&dyn ExchangeOutput, EntryId),
    ) {
        if let Some(channel) = self.channel.upgrade() {
            act(&*channel, self.id);
        }
    }

    pub(in crate::exchange::handles) fn run_response(
        &self,
        act: impl FnOnce(&dyn ResponseOutput, EntryId),
    ) {
        if let Some(channel) = self.channel.upgrade() {
            act(&*channel, self.id);
        }
    }

    pub(in crate::exchange::handles) fn try_output<T>(
        &self,
        act: impl FnOnce(&dyn ExchangeOutput, EntryId) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let channel = self
            .channel
            .upgrade()
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        act(&*channel, self.id)
    }

    pub(in crate::exchange::handles) fn try_response<T>(
        &self,
        act: impl FnOnce(&dyn ResponseOutput, EntryId) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let channel = self
            .channel
            .upgrade()
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        act(&*channel, self.id)
    }

    pub(in crate::exchange::handles) fn query_lifetime(
        &self,
        query: impl FnOnce(&dyn ExchangeLifetime, EntryId) -> bool,
    ) -> Option<bool> {
        self.channel
            .upgrade()
            .map(|channel| query(&*channel, self.id))
    }

    pub(in crate::exchange::handles) fn wait_for_output(
        &self,
        mut poll: impl FnMut(&dyn ExchangeOutput, EntryId, &mut Context<'_>) -> Poll<Result<(), Error>>,
    ) -> impl Future<Output = Result<(), Error>> {
        let mut wait_guard = None;

        poll_fn(move |context| {
            let result = self.poll_output(|channel, id| poll(channel, id, context), Err);

            if result.is_pending() {
                wait_guard.get_or_insert_with(|| OutputWait::new(self));
            } else {
                // Release the wait on completion even if the caller retains the future.
                drop(wait_guard.take());
            }

            result
        })
    }
}

impl Drop for ExchangeRef {
    fn drop(&mut self) {
        let Some(releases) = &self.releases else {
            return;
        };

        self.run_lifetime(|channel, id| match releases {
            Release::Message => channel.release(id),
            Release::Input => channel.release_input(id),
            Release::Output => channel.release_output(id),
        });
    }
}

#[cfg(test)]
#[path = "tests/reference.rs"]
mod tests;
