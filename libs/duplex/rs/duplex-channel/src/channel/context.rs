use std::marker::PhantomData;
use std::rc::Rc;
use std::time::Duration;

use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, Peer};
use duplex_scheduler::Clock;
use duplex_transport::endpoint::{EndpointTransport, FrameSettings, WeakEndpoint};
use duplex_transport::frame::Control;
use duplex_transport::{Driver, Error};
use typecast_binary::BinaryWriter;

use super::dispatch::DeadlineTimer;
use super::input::ControlInput;
use super::lifecycle::SessionLifecycle;
use super::options::ChannelSettings;
use super::output::{ChannelOutput, DeferrableFrame};
use crate::exchange::ExchangeStore;
use crate::keys::EntryId;

pub(in crate::channel) struct ExchangeContext<'a, P: Peer, D: Driver> {
    pub(in crate::channel) store: &'a ExchangeStore,
    pub(in crate::channel) controls: &'a ControlInput,
    pub(in crate::channel) output: &'a ChannelOutput,
    pub(in crate::channel) settings: &'a ChannelSettings,
    pub(in crate::channel) lifecycle: &'a SessionLifecycle<D>,
    pub(in crate::channel) transport: &'a Rc<WeakEndpoint<D>>,
    pub(in crate::channel) peer: PhantomData<fn() -> P>,
}

impl<P: Peer, D: Driver> Copy for ExchangeContext<'_, P, D> {}

impl<P: Peer, D: Driver> Clone for ExchangeContext<'_, P, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, P: Peer, D: Driver> ExchangeContext<'a, P, D> {
    pub(in crate::channel) fn is_live(&self, generation: u64) -> bool {
        self.lifecycle.is_generation(generation) && !self.controls.is_closing()
    }

    pub(in crate::channel) fn verify_generation(&self, generation: u64) -> Result<(), Error> {
        if self.is_live(generation) {
            return Ok(());
        }

        Err(self.end_error())
    }

    pub(in crate::channel) fn end_error(&self) -> Error {
        Error::ChannelEnd(
            self.controls
                .remote_close()
                .or_else(|| self.lifecycle.close_reason())
                .or_else(|| self.lifecycle.last_end_reason())
                .unwrap_or(ErrorCode::ConnectionLoss),
        )
    }

    pub(in crate::channel) fn transport(&self) -> Result<EndpointTransport<D>, Error> {
        self.transport
            .upgrade()
            .ok_or(Error::ChannelEnd(ErrorCode::ConnectionLoss))
    }

    pub(in crate::channel) fn start_input(&self, id: EntryId) {
        if let Some(count) = self.store.streams().start_input(id) {
            self.write_credit(id, count);
        }
    }

    pub(in crate::channel) fn record_activity(
        &self,
        id: EntryId,
        type_id: u32,
    ) -> Result<(), Error> {
        if let Some(timeout) = DeadlineTimer::<D>::find_timeout::<P>(self.settings, type_id) {
            let now =
                DeadlineTimer::current_time(self.transport).ok_or_else(|| self.end_error())?;

            self.store.streams().record_activity(id, now, timeout)?;
        }

        Ok(())
    }

    #[inline]
    pub(in crate::channel) fn record_activity_with_transport(
        &self,
        id: EntryId,
        type_id: u32,
        transport: &EndpointTransport<D>,
    ) -> Result<(), Error> {
        if let Some(timeout) = DeadlineTimer::<D>::find_timeout::<P>(self.settings, type_id) {
            let now = transport.scheduler().now();

            self.store.streams().record_activity(id, now, timeout)?;
        }

        Ok(())
    }

    pub(in crate::channel) fn resume_timeout(&self, id: EntryId, schedule: impl FnOnce(Duration)) {
        if let Some(at) = self
            .store
            .deadlines()
            .resume_timeout(id, || DeadlineTimer::current_time(self.transport))
        {
            schedule(at);
        }
    }

    pub(in crate::channel) fn write_credit(&self, id: EntryId, count: u32) {
        let Some(target) = self
            .store
            .streams()
            .credit_target(id, self.lifecycle.current_connection())
        else {
            return;
        };

        let _ = self.output.write_or_defer(
            self,
            target.connection,
            DeferrableFrame::Credit { target, count },
        );
    }

    pub(in crate::channel) fn post_control(
        &self,
        control: Control,
        connection: Option<ConnectionId>,
        attempt: Option<u64>,
    ) {
        let minor = self
            .lifecycle
            .control_minor()
            .unwrap_or(BinaryWriter::NEWEST_MINOR);
        let Some(transport_ref) = self.transport.upgrade() else {
            return;
        };

        if transport_ref.reason().is_some() {
            return;
        }

        let handshake = matches!(
            control,
            Control::Open { .. } | Control::Listen | Control::Refuse { .. }
        );
        let current = self.lifecycle.attempt();
        let (control, permit) = if handshake {
            let Some(control) =
                self.output
                    .controls()
                    .reserve_handshake(attempt, control, &transport_ref)
            else {
                return;
            };

            control
        } else {
            let Some(permit) = transport_ref.reserve_write() else {
                if let (Control::Close { reason }, Some(connection)) = (control, connection)
                    && self.lifecycle.is_attempt(current)
                    && self.lifecycle.close_reason().is_some()
                    && transport_ref.reason().is_none()
                {
                    self.output.controls().store_close(connection, reason);
                    transport_ref.request_capacity();
                }

                return;
            };

            (control, permit)
        };

        // The driver can close or replace this session while reporting its queue depth.
        if !self.lifecycle.is_attempt(current) || transport_ref.reason().is_some() {
            return;
        }

        let _ = permit.write(
            FrameSettings {
                connection,
                bundle: self.settings.bundle,
                minor,
                limit: usize::MAX,
            },
            |frames| frames.write_control(&control),
            || {},
        );
    }
}
