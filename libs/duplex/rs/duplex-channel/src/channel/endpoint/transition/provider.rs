use duplex_core::{CORE, Peer};
use duplex_transport::Driver;
use duplex_transport::frame::Control;

use super::{Event, TransitionCall};
use crate::endpoint::{
    AckControl, Commit, Completion, ProviderHost, RefuseControl, SessionProposal,
};

impl<P: Peer, D: Driver> TransitionCall<'_, P, D> {
    fn open_id(&self) -> Option<u32> {
        match self.event {
            Event::Input {
                control: &Control::Open { id, .. },
                ..
            } if self.is_valid() => Some(id),
            _ => None,
        }
    }

    /// The ID of the claimed `Open` that this call completes.
    pub(super) fn decision_id(&self) -> Option<u32> {
        self.channel
            .lifecycle
            .client_request_id()
            .filter(|_| matches!(self.event, Event::Decision) && self.is_valid())
    }

    pub(super) fn is_decision(&self) -> bool {
        self.decision_id().is_some()
    }
}

impl<P: Peer, D: Driver> ProviderHost for TransitionCall<'_, P, D> {
    fn has_pending_output(&self) -> bool {
        self.channel.output.controls().has_pending_handshake()
    }

    fn is_claimed(&self) -> bool {
        self.channel.lifecycle.client_request_id().is_some()
    }

    fn listen(&self) {
        if matches!(self.event, Event::Start) && self.is_valid() && self.is_idle() {
            self.used.set(true);
            self.channel
                .exchange()
                .post_control(Control::Listen, None, Some(self.epoch));
        }
    }

    fn claim(&self) -> Option<Completion> {
        let id = self.open_id()?;

        if !self.is_idle() {
            return None;
        }

        self.used.set(true);

        let epoch = self.channel.lifecycle.claim(id);

        Some(Completion {
            endpoint: self.channel.this.clone(),
            epoch,
        })
    }

    fn replay(&self, control: &AckControl) {
        if let Some(id) = self.open_id()
            && self.channel.lifecycle.is_current(control.connection)
        {
            self.used.set(true);
            self.channel
                .exchange()
                .post_control(Self::create_ack(id, control), None, None);
        }
    }

    fn refuse(&self, control: RefuseControl) {
        let id = if let Some(id) = self.decision_id() {
            self.channel.lifecycle.reject();
            if let Some(monitor) = &self.channel.lifecycle.monitor {
                monitor.refuse(control.reason);
            }

            id
        } else if let Some(id) = self
            .open_id()
            .filter(|&id| self.channel.lifecycle.client_request_id() != Some(id))
        {
            id
        } else {
            return;
        };

        self.used.set(true);
        self.channel.exchange().post_control(
            Control::Refuse {
                id,
                reason: control.reason,
                core: CORE,
                protocol: control.protocol,
                majors: control.majors,
                payload: control.payload,
            },
            None,
            None,
        );
    }

    fn has_capacity(&self) -> bool {
        self.is_decision()
            && self
                .channel
                .transport
                .upgrade()
                .is_some_and(|transport| transport.has_capacity())
            && self.is_decision()
    }

    fn request_capacity(&self) {
        if self.is_decision()
            && let Some(transport) = self.channel.transport.upgrade()
        {
            self.used.set(true);
            self.channel.output.controls().store_open(self.epoch);
            if let Some(monitor) = &self.channel.lifecycle.monitor {
                monitor.await_output();
            }

            transport.request_capacity();
        }
    }

    fn random_bytes(&self) -> Option<[u8; 16]> {
        if !self.is_decision() {
            return None;
        }

        let bytes = self.channel.transport.upgrade()?.random_bytes();

        self.is_decision().then_some(bytes)
    }

    fn commit(&self, control: &AckControl, proposal: &SessionProposal) -> Commit {
        self.commit_session(control, proposal)
    }
}
