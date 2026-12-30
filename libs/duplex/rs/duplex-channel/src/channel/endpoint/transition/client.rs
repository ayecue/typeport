use duplex_core::{CORE, ErrorCode, Peer};
use duplex_transport::Driver;
use duplex_transport::frame::{CORE_MAJOR, Control};

use super::{Event, TransitionCall};
use crate::channel::session::Session;
use crate::endpoint::{ClientHost, FailureDetail, OpenControl, SessionProposal};

impl<P: Peer, D: Driver> TransitionCall<'_, P, D> {
    fn is_handshake_in_flight(&self) -> bool {
        self.is_valid() && self.is_idle()
    }
}

impl<P: Peer, D: Driver> ClientHost for TransitionCall<'_, P, D> {
    fn open(&self, control: &OpenControl<'_>) {
        if self.is_handshake_in_flight()
            && matches!(
                self.event,
                Event::Start
                    | Event::Tick
                    | Event::Input {
                        control: Control::Listen,
                        ..
                    }
            )
        {
            self.used.set(true);
            self.channel.exchange().post_control(
                Control::Open {
                    id: self.channel.initial_id,
                    core: CORE,
                    protocol: control.protocol,
                    fingerprint: control.fingerprint,
                    payload: control.payload.to_vec(),
                },
                None,
                Some(self.epoch),
            );
        }
    }

    fn install(&self, proposal: SessionProposal) {
        let Event::Input {
            control:
                &Control::Ack {
                    id,
                    connection,
                    core,
                    protocol,
                    ..
                },
            ..
        } = self.event
        else {
            return;
        };

        if self.is_handshake_in_flight() && id == self.channel.initial_id {
            self.used.set(true);

            let session = Session {
                core,
                protocol,
                codec: proposal.codec,
            };
            let effects = self.channel.lifecycle.activate(
                connection,
                session,
                proposal.deprecation,
                proposal.detail.0,
            );

            self.channel.apply(effects);
        }
    }

    fn fail(&self, reason: ErrorCode, detail: FailureDetail) {
        if !self.is_handshake_in_flight() {
            return;
        }

        let connection = match self.event {
            Event::Input {
                control: &Control::Ack { id, connection, .. },
                ..
            } if id == self.channel.initial_id => Some(connection),
            Event::Input {
                control: &Control::Refuse { id, .. },
                ..
            } if id == self.channel.initial_id => None,
            Event::Tick => None,
            Event::Input {
                control: Control::Listen,
                core,
            } if core != CORE_MAJOR => None,
            _ => return,
        };

        self.used.set(true);

        let effects = self
            .channel
            .lifecycle
            .fail_open(reason, connection, detail.0);

        self.channel.apply(effects);
    }
}
