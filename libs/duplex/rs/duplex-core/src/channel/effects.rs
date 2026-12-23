use typecast_binary::BinaryWriter;

use super::connection::{Effect, EffectContainer};
use super::state::ChannelState;
use crate::channel::connection::{OpenOutcome, PendingConnection};
use crate::connection_id::ConnectionId;
use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::Control;
use crate::protocol::{Peer, Protocol};

impl<P: Peer, D: Driver> ChannelState<P, D> {
    pub(crate) fn apply(&self, effects: EffectContainer<P::Protocol>) {
        self.refresh_active();
        for effect in effects {
            match effect {
                Effect::Post {
                    control,
                    connection,
                } => self.post_control(&control, connection),
                Effect::Connection {
                    connection,
                    session,
                } => {
                    self.flush_queue(connection, &session);
                }
                Effect::Open { id, open } => self.handle_open(id, open),
                Effect::End { connection, reason } => self.handle_end(connection, reason),
                Effect::Close(reason) => self.handle_close(reason),
                Effect::Health(health) => self.hooks.notify_health(health),
                Effect::Enter(state) => self.hooks.enter(&state),
            }
        }
    }

    fn handle_end(&self, connection: Option<ConnectionId>, reason: ErrorCode) {
        if let (Some(connection), Some(transport)) = (connection, self.transport.upgrade()) {
            transport.release(Self::create_route(Some(connection)));
        }

        self.fragments.borrow_mut().clear();
        self.handshake_fragments.take();
        self.remove_fragment_mark();
        self.deadline.take();
        self.write_retry.take();
        self.deferred_frames.borrow_mut().clear();
        self.messages
            .borrow_mut()
            .release_all(&Error::ChannelEnd(reason));
    }

    /// Drops the frame if the queued bytes exceed their limit.
    fn post_control(&self, control: &Control, connection: Option<ConnectionId>) {
        let minor = self
            .connection
            .borrow()
            .session()
            .map_or(BinaryWriter::NEWEST_MINOR, |session| session.core.minor);
        let Some(transport) = self.transport.upgrade() else {
            return;
        };
        let _ = transport.write(
            Self::create_route(connection),
            self.settings.bundle,
            minor,
            usize::MAX,
            |frames| frames.write_control(control),
        );
    }

    fn handle_close(&self, reason: ErrorCode) {
        self.health_checks.take();
        self.open_retry.take();
        self.deadline.take();
        if let Some(transport) = self.transport.upgrade() {
            transport.flush_all();
            transport.detach(self.endpoint());
        }

        let emitters: Vec<_> = self.close_emitters.borrow_mut().drain(..).collect();

        for emitter in emitters {
            let _ = emitter.send(reason);
        }
    }

    fn handle_open(&self, id: u32, open: <P::Protocol as Protocol>::Open) {
        let Some(handler) = self.handlers.connect_dispatch() else {
            let outcome = if <P::Protocol as Protocol>::HANDSHAKE {
                Err(ErrorCode::UnhandledMessage)
            } else {
                (self.handshake.create_unit_ack)().map_err(|_| ErrorCode::MalformedMessage)
            };

            self.handle_open_result(id, outcome.map_err(Err));

            return;
        };
        let this = std::rc::Weak::clone(&self.this);

        handler(
            open,
            PendingConnection::new(move |outcome| {
                if let Some(channel) = this.upgrade() {
                    channel.handle_open_result(id, outcome);
                }
            }),
        );
    }

    fn handle_open_result(&self, id: u32, outcome: OpenOutcome<P::Protocol>) {
        let Some(transport) = self.transport.upgrade() else {
            return;
        };

        if !transport.has_capacity() {
            let this = std::rc::Weak::clone(&self.this);
            let timer = transport.schedule_capacity_retry(move || {
                if let Some(channel) = this.upgrade() {
                    channel.open_retry.take();
                    channel.handle_open_result(id, outcome);
                }
            });

            self.open_retry.replace(Some(timer));

            return;
        }

        let random = transport.driver().random_bytes();
        let effects = self
            .connection
            .borrow_mut()
            .handle_open_result(id, outcome, random);

        self.apply(effects);
    }
}
