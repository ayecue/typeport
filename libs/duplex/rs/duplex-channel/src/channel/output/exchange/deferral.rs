use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_core::{ConnectionId, Peer};
use duplex_transport::endpoint::{FrameSettings, WritePermit};
use duplex_transport::{Driver, Error};

use super::DeferrableFrame;
use crate::channel::context::ExchangeContext;
use crate::channel::output::ChannelOutput;
use crate::exchange::ExchangeStore;
use crate::keys::EntryId;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::channel) enum FlushOutcome {
    Complete,
    WaitForCapacity,
    SessionEnd,
}

impl ChannelOutput {
    pub(in crate::channel) fn discard_deferred_credit(
        &self,
        store: &ExchangeStore,
        id: EntryId,
        kind: FrameKind,
    ) {
        if !self.exchange_frames.is_empty()
            && let Some(exchange_id) = store.handles().exchange_id(id)
        {
            self.exchange_frames.discard_credit(kind, exchange_id);
        }
    }

    pub(in crate::channel) fn write_or_defer<P: Peer, D: Driver>(
        &self,
        exchange: &ExchangeContext<'_, P, D>,
        connection: ConnectionId,
        frame: DeferrableFrame,
    ) -> bool {
        let Some(generation) = exchange
            .lifecycle
            .current_generation()
            .filter(|_| exchange.lifecycle.is_current(connection))
        else {
            return true;
        };

        let Some(transport) = exchange.transport.upgrade() else {
            return true;
        };

        let permit = match self.flush_deferred_frames(exchange, Some(generation)) {
            FlushOutcome::SessionEnd => return true,
            FlushOutcome::Complete => transport.reserve_item(),
            FlushOutcome::WaitForCapacity => None,
        };

        // The driver can deliver a reply or Close while reporting capacity.
        if !exchange.is_live(generation) || !frame.is_current(exchange.store, connection) {
            return true;
        }

        if let Some(permit) = permit {
            Self::write_deferrable_frame(permit, exchange, connection, generation, &frame);

            return true;
        }

        // MessageEnd may already precede dispatch. Its initial grant is immediate only.
        if matches!(&frame, DeferrableFrame::Credit { target, .. } if target.input_complete) {
            return true;
        }

        let can_defer = self
            .exchange_frames
            .push(frame, exchange.settings.limits.incoming_items);

        if can_defer {
            self.request_capacity(&transport);
        }

        can_defer
    }

    pub(in crate::channel) fn flush_deferred_frames<P: Peer, D: Driver>(
        &self,
        exchange: &ExchangeContext<'_, P, D>,
        expected_generation: Option<u64>,
    ) -> FlushOutcome {
        if expected_generation.is_some_and(|generation| !exchange.is_live(generation)) {
            return FlushOutcome::SessionEnd;
        }

        if self.exchange_frames.is_empty() {
            return FlushOutcome::Complete;
        }

        self.drain_frames(exchange)
    }

    #[cold]
    fn drain_frames<P: Peer, D: Driver>(
        &self,
        exchange: &ExchangeContext<'_, P, D>,
    ) -> FlushOutcome {
        let Some(transport) = exchange.transport.upgrade() else {
            return FlushOutcome::SessionEnd;
        };
        let Some(connection) = exchange.lifecycle.current_connection() else {
            return FlushOutcome::SessionEnd;
        };
        let Some(generation) = exchange.lifecycle.current_generation() else {
            return FlushOutcome::SessionEnd;
        };

        loop {
            if !exchange.is_live(generation) {
                return FlushOutcome::SessionEnd;
            }

            let permit = transport.reserve_next();

            if !exchange.is_live(generation) {
                return FlushOutcome::SessionEnd;
            }

            let Some(permit) = permit else {
                self.request_capacity(&transport);

                return FlushOutcome::WaitForCapacity;
            };

            let Some(frame) = self.exchange_frames.pop() else {
                return FlushOutcome::Complete;
            };

            if frame.is_current(exchange.store, connection) {
                Self::write_deferrable_frame(permit, exchange, connection, generation, &frame);
            }

            if !exchange.is_live(generation) {
                return FlushOutcome::SessionEnd;
            }

            if self.exchange_frames.is_empty() {
                return FlushOutcome::Complete;
            }
        }
    }

    fn write_deferrable_frame<P: Peer, D: Driver>(
        permit: WritePermit<'_, D>,
        exchange: &ExchangeContext<'_, P, D>,
        connection: ConnectionId,
        generation: u64,
        frame: &DeferrableFrame,
    ) {
        let Some((current_gen, session)) =
            exchange.lifecycle.find_session_with_generation(connection)
        else {
            return;
        };

        if current_gen != generation {
            return;
        }

        let target = FrameSettings {
            connection: Some(connection),
            bundle: exchange.settings.bundle,
            minor: session.minor(),
            limit: exchange.settings.max_message,
        };

        // The peer cannot make progress without this rejection, credit or cancellation.
        if let Err(Error::Rejection(ErrorCode::Overload)) =
            permit.write(target, |frames| frame.write(frames), || {})
            && let Some(transport) = exchange.transport.upgrade()
            && let Some(channel) = transport.endpoint()
        {
            channel.close(ErrorCode::Overload);
        }
    }
}
