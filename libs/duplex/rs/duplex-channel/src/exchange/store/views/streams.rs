use std::cell::RefCell;
use std::task::{Context, Poll};
use std::time::Duration;

use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use super::StoreData;
use crate::exchange::Event;
use crate::exchange::store::entry::{CreditTarget, Entry};
use crate::exchange::store::stream::{OutputHandle, StreamPair};
use crate::keys::EntryId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResponseAction {
    Ignore,
    CheckError,
    EnqueueSettlement,
}

#[derive(Clone, Copy)]
pub(crate) struct StreamView<'a> {
    inner: &'a RefCell<StoreData>,
}

impl<'a> StreamView<'a> {
    pub(in crate::exchange::store) fn new(inner: &'a RefCell<StoreData>) -> Self {
        Self { inner }
    }

    pub(crate) fn credit_target(
        self,
        id: EntryId,
        current_connection: Option<ConnectionId>,
    ) -> Option<CreditTarget> {
        self.inner
            .borrow()
            .slots
            .get(id)?
            .credit_target(id, current_connection)
    }

    pub(crate) fn outbound_frame_target(self, exchange_id: u32) -> Option<(EntryId, u32, u32)> {
        let store = self.inner.borrow();
        let id = store.find_response_target(exchange_id)?;
        let (type_id, item_count) = store.slots.get(id)?.outbound_frame_target();

        Some((id, type_id, item_count))
    }

    pub(crate) fn inbound_stream_target(
        self,
        exchange_id: u32,
        record_activity: impl FnOnce(EntryId, u32) -> Result<(), Error>,
    ) -> Option<(EntryId, u32, u32, u32)> {
        let (id, type_id) = {
            let store = self.inner.borrow();
            let id = store.ids.find_inbound(exchange_id)?;
            let entry = store.slots.get(id).filter(|entry| entry.has_input())?;

            (id, entry.type_id())
        };

        record_activity(id, type_id).ok()?;

        // A clock callback can cancel the request and immediately reuse its exchange ID.
        let store = self.inner.borrow();
        let entry = store.slots.get(id).filter(|entry| entry.is_active())?;
        let (remote_type_id, item_count) = entry.inbound_stream_target()?;

        Some((id, remote_type_id, type_id, item_count))
    }

    pub(crate) fn push_inbound_stream_event(
        self,
        id: EntryId,
        event: Event,
        count_item: bool,
    ) -> bool {
        let (has_input, waker) = {
            let mut store = self.inner.borrow_mut();
            let Some(entry) = store.slots.get_mut(id) else {
                return false;
            };

            entry.push_inbound_stream_event(event, count_item)
        };

        if let Some(waker) = waker {
            waker.wake();
        }

        has_input
    }

    pub(crate) fn push_inbound_stream_items(
        self,
        id: EntryId,
        events: &mut dyn Iterator<Item = Event>,
        count_items: bool,
    ) -> bool {
        let (has_input, waker) = {
            let mut store = self.inner.borrow_mut();
            let Some(entry) = store.slots.get_mut(id) else {
                return false;
            };

            entry.push_inbound_stream_items(events, count_items)
        };

        if let Some(waker) = waker {
            waker.wake();
        }

        has_input
    }

    pub(crate) fn deliver_outbound_response_segment(
        self,
        id: EntryId,
        is_start: bool,
        event: Event,
        count_item: bool,
        defer: bool,
    ) -> ResponseAction {
        let (delivery, waker) = {
            let mut store = self.inner.borrow_mut();
            let Some(entry) = store.slots.get_mut(id) else {
                return ResponseAction::Ignore;
            };

            entry.deliver_outbound_response_segment(is_start, event, count_item, defer)
        };

        if let Some(waker) = waker {
            waker.wake();
        }

        delivery
    }

    pub(crate) fn deliver_outbound_response_items(
        self,
        id: EntryId,
        events: &mut dyn Iterator<Item = Event>,
        count_items: bool,
        defer: bool,
    ) -> (ResponseAction, usize) {
        let (delivery, deferred_count, waker) = {
            let mut store = self.inner.borrow_mut();
            let Some(entry) = store.slots.get_mut(id) else {
                return (ResponseAction::Ignore, 0);
            };

            entry.deliver_outbound_response_items(events, count_items, defer)
        };

        if let Some(waker) = waker {
            waker.wake();
        }

        (delivery, deferred_count)
    }

    pub(crate) fn grant_credit(
        self,
        for_message: bool,
        exchange_id: u32,
        count: u32,
        resume: impl FnOnce(EntryId),
    ) {
        let grant = {
            let mut store = self.inner.borrow_mut();
            let target = if for_message {
                store.find_response_target(exchange_id)
            } else {
                store.ids.find_inbound(exchange_id)
            };

            target.and_then(|id| {
                let pair = store.slots.get_mut(id)?.streams_mut()?;

                pair.grant_output_credit(count).map(|waker| (id, waker))
            })
        };

        if let Some((id, waker)) = grant {
            if !for_message {
                resume(id);
            }

            waker.wake();
        }
    }

    pub(crate) fn cancel_credit_wait(self, id: EntryId) -> bool {
        self.inner
            .borrow_mut()
            .slots
            .get_mut(id)
            .and_then(Entry::streams_mut)
            .and_then(|pair| pair.output.as_mut())
            .is_some_and(OutputHandle::cancel_credit_wait)
    }

    pub(crate) fn start_input(self, id: EntryId) -> Option<u32> {
        self.inner
            .borrow_mut()
            .slots
            .get_mut(id)
            .and_then(Entry::streams_mut)
            .and_then(StreamPair::start_input)
    }

    pub(crate) fn poll_input_event(
        self,
        id: EntryId,
        context: &mut Context<'_>,
    ) -> Poll<(Event, Option<u32>)> {
        let mut store = self.inner.borrow_mut();
        let Some(streams) = store.slots.get_mut(id).and_then(Entry::streams_mut) else {
            return Poll::Ready((
                Event::Error(Error::ChannelEnd(ErrorCode::ClosedChannel)),
                None,
            ));
        };

        streams.poll_input_event(context)
    }

    pub(crate) fn poll_output(
        self,
        id: EntryId,
        context: &mut Context<'_>,
        poll: fn(&mut OutputHandle, &mut Context<'_>) -> Poll<Result<(), Error>>,
    ) -> Poll<Result<(), Error>> {
        let mut store = self.inner.borrow_mut();
        let entry = store
            .slots
            .get_mut(id)
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        entry
            .streams_mut()
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?
            .poll_output(context, poll)
    }

    pub(crate) fn acquire_outbound_stream(
        self,
        id: EntryId,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(u32, u32, u32), Error>> {
        let mut store = self.inner.borrow_mut();
        let entry = store
            .slots
            .get_mut(id)
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        entry.acquire_outbound_stream(context)
    }

    pub(crate) fn acquire_response_target(
        self,
        id: EntryId,
        context: Option<&mut Context<'_>>,
    ) -> Poll<Result<(u32, u32, ConnectionId, u32), Error>> {
        let mut store = self.inner.borrow_mut();
        let entry = store
            .slots
            .get_mut(id)
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        entry.acquire_response_target(context)
    }

    pub(crate) fn record_activity(
        self,
        id: EntryId,
        now: Duration,
        timeout: Duration,
    ) -> Result<(), Error> {
        let mut store = self.inner.borrow_mut();
        let entry = store
            .slots
            .get_mut(id)
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;

        entry.verify_output()?;
        entry.record_activity(now, timeout);

        Ok(())
    }

    pub(crate) fn verify_output(self, id: EntryId) -> Result<(), Error> {
        self.inner
            .borrow()
            .slots
            .get(id)
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?
            .verify_output()
    }

    pub(crate) fn take_all_credit(self, id: EntryId) -> Result<u32, Error> {
        self.inner
            .borrow_mut()
            .slots
            .get_mut(id)
            .and_then(Entry::streams_mut)
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?
            .take_all_credit()
    }

    pub(crate) fn count_stream_item(self, id: EntryId, stream: usize) {
        if let Some(entry) = self.inner.borrow_mut().slots.get_mut(id) {
            entry.count_item(stream);
        }
    }

    pub(crate) fn finish_bulk_items(
        self,
        id: EntryId,
        stream: usize,
        remaining_credit: u32,
        item_count: u32,
    ) {
        let mut store = self.inner.borrow_mut();

        if let Some(entry) = store.slots.get_mut(id) {
            entry.finish_bulk_items(stream, remaining_credit, item_count);
        }
    }
}
