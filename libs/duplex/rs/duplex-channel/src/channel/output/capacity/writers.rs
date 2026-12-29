use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use duplex_core::Peer;
use duplex_core::definition::ErrorCode;
use duplex_transport::endpoint::{EndpointTransport, Teardown, WeakEndpoint};
use duplex_transport::{Driver, Error};

use crate::channel::context::ExchangeContext;
use crate::channel::output::{ChannelOutput, FlushOutcome};
use crate::keys::{EntryId, WriteWaiterKey};

impl ChannelOutput {
    #[inline]
    pub(in crate::channel) fn try_fast_item_transport<P: Peer, D: Driver>(
        &self,
        exchange: &ExchangeContext<'_, P, D>,
    ) -> Option<(EndpointTransport<D>, u64)> {
        if !self.exchange_frames.is_empty() || self.capacity.has_write_wakers() {
            return None;
        }

        let transport = exchange.transport.upgrade()?;
        let generation = exchange.lifecycle.current_generation()?;

        if !transport.can_resume_item() || !exchange.is_live(generation) {
            return None;
        }

        Some((transport, generation))
    }

    #[inline]
    pub(in crate::channel) fn poll_write_capacity<P: Peer, D: Driver>(
        &self,
        exchange: &ExchangeContext<'_, P, D>,
        id: EntryId,
        context: &Context<'_>,
    ) -> Poll<Result<(), Error>> {
        let transport_ref = exchange
            .transport
            .upgrade()
            .ok_or(Error::ChannelEnd(ErrorCode::ClosedChannel))?;
        let generation = exchange.lifecycle.current_generation();
        let had_grant = transport_ref.release_write_grant(Some(WriteWaiterKey::new(id)));
        let can_write = if !had_grant && !transport_ref.can_resume_item() {
            false
        } else if !had_grant && self.exchange_frames.is_empty() {
            true
        } else {
            self.flush_deferred_frames(exchange, generation) == FlushOutcome::Complete
                && transport_ref.has_item_capacity()
        };

        if let Some(generation) = generation {
            exchange.verify_generation(generation)?;
        }

        if can_write {
            if self.capacity.has_write_wakers() {
                self.capacity.remove_waker(id);
            }

            return Poll::Ready(Ok(()));
        }

        // A final response during the capacity check has already woken this exchange.
        exchange.store.streams().verify_output(id)?;
        self.capacity.register_waker(id, context.waker().clone());
        self.request_capacity(&transport_ref);

        Poll::Pending
    }

    pub(in crate::channel) fn withdraw_write<D: Driver>(
        &self,
        transport: &Rc<WeakEndpoint<D>>,
        id: EntryId,
    ) -> Option<Waker> {
        let waker = self.capacity.remove_waker(id);

        if let Some(transport) = transport.upgrade() {
            transport.release_write_grant(Some(WriteWaiterKey::new(id)));
            if waker.is_some() {
                transport.refresh_capacity();
            }
        }

        waker
    }

    pub(in crate::channel) fn invalidate_write<D: Driver>(
        &self,
        transport: &Rc<WeakEndpoint<D>>,
        id: EntryId,
    ) {
        if let Some(waker) = self.withdraw_write(transport, id) {
            waker.wake();
        }
    }

    pub(in crate::channel) fn wake_writers<D: Driver>(
        &self,
        transport: &Rc<WeakEndpoint<D>>,
        teardown: &mut Teardown,
    ) {
        if let Some(transport) = transport.upgrade() {
            teardown.run(|| {
                transport.release_write_grant(None);
            });
        }

        for waker in self.capacity.take_all_wakers().into_values() {
            teardown.run(|| waker.wake());
        }
    }
}
