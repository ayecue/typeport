use duplex_core::Peer;
use duplex_transport::Driver;
use duplex_transport::endpoint::Teardown;
use duplex_transport::frame::Control;

use super::{ChannelOutput, FlushOutcome, PendingSender};
use crate::channel::context::ExchangeContext;
use crate::keys::WriteWaiterKey;

impl ChannelOutput {
    pub(in crate::channel) fn resume<P: Peer, D: Driver>(
        &self,
        exchange: ExchangeContext<'_, P, D>,
        finish_open: impl FnOnce(u64),
    ) {
        if let Some((attempt, control)) = self.controls().take_handshake() {
            if exchange.lifecycle.close_reason().is_none()
                && attempt.is_none_or(|attempt| exchange.lifecycle.is_attempt(attempt))
            {
                exchange.post_control(control, None, attempt);
                if self.needs_capacity(exchange.lifecycle.has_active(), exchange.store.queue_len())
                    && let Some(transport) = exchange.transport.upgrade()
                {
                    transport.request_capacity();
                }
            }

            return;
        }

        if let Some(open) = self.controls().take_open() {
            if exchange.lifecycle.close_reason().is_none() {
                finish_open(open);
                if self.needs_capacity(exchange.lifecycle.has_active(), exchange.store.queue_len())
                    && let Some(transport) = exchange.transport.upgrade()
                {
                    transport.request_capacity();
                }
            }

            return;
        }

        if let Some((connection, reason)) = self.controls().take_close() {
            exchange.post_control(Control::Close { reason }, Some(connection), None);
            self.detach_after_close(exchange.transport);

            return;
        }

        if !self.capacity().take_capacity_request() {
            return;
        }

        if !exchange.controls.is_closing()
            && let Ok(Some((connection, generation, session))) = exchange.lifecycle.active_route()
            && self.flush_deferred_frames(&exchange, Some(generation)) == FlushOutcome::Complete
            && exchange.is_live(generation)
        {
            PendingSender::new(exchange).flush_queue(connection, generation, &session);
        }

        if let Some(transport) = exchange.transport.upgrade() {
            let mut teardown = Teardown::default();

            if transport.has_capacity() {
                let response = self.capacity().pop_deferred_response();

                if let Some((_, write)) = response {
                    teardown.run(write);
                }
            }

            if transport.has_capacity()
                && let Some((id, waker)) = self.capacity().next_writer()
            {
                let key = WriteWaiterKey::new(id);
                let mut was_woken = false;

                transport.grant_write(key);
                teardown.run(|| {
                    waker.wake();
                    was_woken = true;
                });
                // Without a wake, the writer's task may never use or release the grant.
                if !was_woken {
                    transport.release_write_grant(Some(key));
                }
            }

            if self.capacity().has_write_wakers() || self.capacity().has_deferred_responses() {
                self.request_capacity(&transport);
            }

            teardown.finish();
        }
    }
}
