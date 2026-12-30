use std::cell::Cell;

use duplex_core::{ConnectionId, Peer, Side};
use duplex_transport::Driver;
use duplex_transport::frame::Control;

use crate::channel::endpoint::ChannelEndpoint;
use crate::endpoint::{Input, Resume, Transition, TransitionHost};

pub(super) enum Event<'a> {
    Start,
    Tick,
    Input { control: &'a Control, core: u8 },
    Decision,
}

/// The epoch also invalidates a suspended outer call after a nested transition.
pub(in crate::channel::endpoint) struct TransitionCall<'a, P: Peer, D: Driver> {
    pub(super) channel: &'a ChannelEndpoint<P, D>,
    pub(super) event: Event<'a>,
    pub(super) epoch: u64,
    pub(super) used: Cell<bool>,
}

impl<'a, P: Peer, D: Driver> TransitionCall<'a, P, D> {
    fn new(channel: &'a ChannelEndpoint<P, D>, event: Event<'a>) -> Self {
        Self {
            channel,
            event,
            epoch: channel.lifecycle.attempt(),
            used: Cell::new(false),
        }
    }

    pub(super) fn is_valid(&self) -> bool {
        !self.used.get()
            && self.channel.eligible
            && self.channel.lifecycle.is_attempt(self.epoch)
            && self.channel.lifecycle.close_reason().is_none()
            && !self.channel.input.controls.is_closing()
            && !self.channel.input.controls.is_retiring()
            && self
                .channel
                .transport
                .upgrade()
                .is_some_and(|transport| transport.reason().is_none())
    }

    /// Whether no attempt is claimed and no session is installed.
    pub(super) fn is_idle(&self) -> bool {
        !self.channel.lifecycle.has_active() && self.channel.lifecycle.client_request_id().is_none()
    }

    pub(in crate::channel::endpoint) fn start(channel: &'a ChannelEndpoint<P, D>) {
        let call = Self::new(channel, Event::Start);

        if !call.is_valid() || !call.is_idle() {
            return;
        }

        let init = channel.state();

        channel.policy.start(&Transition::new(&call));
        if channel.lifecycle.is_attempt(call.epoch) && channel.lifecycle.close_reason().is_none() {
            channel.events.enter(&init);
        }
    }

    pub(in crate::channel::endpoint) fn check(channel: &'a ChannelEndpoint<P, D>) {
        let call = Self::new(channel, Event::Tick);

        if call.is_valid()
            && let Some(threshold) = channel.lifecycle.initial_threshold()
        {
            channel.policy.check(&Transition::new(&call), threshold);
        }
    }

    pub(in crate::channel::endpoint) fn receive(
        channel: &'a ChannelEndpoint<P, D>,
        control: &'a Control,
        core: u8,
    ) {
        let call = Self::new(channel, Event::Input { control, core });

        if call.is_valid()
            && let Some(input) = Input::from_control(control, P::Side::ROLE)
        {
            channel.policy.receive(&Transition::new(&call), input);
        }
    }

    pub(in crate::channel::endpoint) fn resume(channel: &'a ChannelEndpoint<P, D>, epoch: u64) {
        let call = Self::new(channel, Event::Decision);

        if epoch == call.epoch && call.is_decision() {
            channel.policy.resume(&Transition::new(&call));
        }
    }
}

impl<P: Peer, D: Driver> TransitionHost for TransitionCall<'_, P, D> {
    fn is_current(&self) -> bool {
        self.is_valid()
            && (!matches!(self.event, Event::Decision)
                || self.channel.lifecycle.client_request_id().is_some())
    }

    fn sender_core(&self) -> Option<u8> {
        match self.event {
            Event::Input { core, .. } => Some(core),
            Event::Start | Event::Tick | Event::Decision => None,
        }
    }

    fn connection(&self) -> Option<ConnectionId> {
        self.channel.lifecycle.current_connection()
    }
}

impl<P: Peer, D: Driver> Resume for ChannelEndpoint<P, D> {
    fn is_pending(&self, epoch: u64) -> bool {
        self.lifecycle.client_request_id().is_some()
            && self.lifecycle.is_attempt(epoch)
            && self
                .transport
                .upgrade()
                .is_some_and(|transport| transport.reason().is_none())
    }

    fn resume_attempt(&self, epoch: u64) {
        TransitionCall::resume(self, epoch);
    }

    fn cancel_output(&self, epoch: u64) {
        if self.is_pending(epoch) {
            self.output.cancel_handshake_retry(&self.transport);
        }
    }
}
