use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, Peer};
use duplex_transport::Driver;
use duplex_transport::endpoint::{Endpoint, Teardown};
use duplex_transport::frame::Control;

use super::ChannelEndpoint;
use super::transition::TransitionCall;
use crate::channel::connection::{Effect, EffectContainer};
use crate::channel::lifecycle::ConnectionEffectHandler;
use crate::endpoint::DeferredInput;

impl<P: Peer, D: Driver> ChannelEndpoint<P, D> {
    pub(in crate::channel) fn close(&self, reason: ErrorCode) {
        // A callback of another channel can close this one before the transport's teardown reaches it.
        if let Some(reason) = self
            .transport
            .upgrade()
            .and_then(|transport| transport.reason())
        {
            self.handle_disconnect(reason);

            return;
        }

        let effects = self.lifecycle.close(reason, true);
        let mut teardown = Teardown::default();

        if reason == ErrorCode::Overload
            && !effects.is_empty()
            && let Some(observer) = self
                .lifecycle
                .monitor
                .as_ref()
                .and_then(|monitor| monitor.observer.as_ref())
        {
            teardown.run(|| observer.publish(crate::ChannelFact::OverloadClosed));
        }

        teardown.run(|| self.apply(effects));
        if let Some(transport) = self.transport.upgrade() {
            teardown.run(|| transport.flush_all());
        }

        teardown.finish();
    }

    pub(in crate::channel) fn detach_after_close(&self) {
        self.output.detach_after_close(&self.transport);
    }

    pub(in crate::channel) fn check(&self) {
        if !self.lifecycle.has_active() {
            TransitionCall::check(self);

            return;
        }

        let effects = self.lifecycle.check();

        self.apply(effects);
    }

    pub(super) fn apply(&self, effects: EffectContainer) {
        let mut teardown = Teardown::default();
        let _finalize = self.lifecycle.monitor.as_ref().and_then(|monitor| {
            if let Some(Effect::End {
                reason,
                final_close,
                ..
            }) = effects.first()
            {
                monitor.retire(
                    self,
                    *reason,
                    *final_close,
                    || self.lifecycle.did_handshake_fail(),
                    &mut teardown,
                )
            } else {
                None
            }
        });
        let on_deferred_input = |input: DeferredInput| {
            TransitionCall::receive(self, input.control(), input.core());
        };

        ConnectionEffectHandler::new(
            self.exchange(),
            &self.input,
            &self.events,
            &self.deadlines,
            &*self.policy,
            &|| TransitionCall::start(self),
            &on_deferred_input,
        )
        .apply(effects, teardown);
    }

    pub(super) fn handle_transport_end(&self, reason: ErrorCode) {
        let detail = self
            .transport
            .upgrade()
            .filter(|_| reason == ErrorCode::VersionMismatch && !self.lifecycle.has_active())
            .and_then(|transport| transport.peer_core())
            .and_then(|core| self.policy.create_core_mismatch_detail(core));
        let effects = match detail {
            Some(detail) => self.lifecycle.fail_open(reason, None, detail.0),
            None => self.lifecycle.close(reason, false),
        };

        self.apply(effects);
    }

    pub(super) fn apply_control(
        &self,
        control: Control,
        connection: Option<ConnectionId>,
        core: u8,
    ) {
        if matches!(
            control,
            Control::Open { .. } | Control::Listen | Control::Ack { .. } | Control::Refuse { .. }
        ) {
            TransitionCall::receive(self, &control, core);

            return;
        }

        let effects = self.lifecycle.handle_control(control, connection);

        self.apply(effects);
    }

    pub(super) fn record_activity(&self) {
        let effects = self.lifecycle.record_activity();

        if !effects.is_empty() {
            self.apply(effects);
        }
    }
}
