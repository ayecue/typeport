use duplex_core::Peer;
use duplex_transport::endpoint::FrameSettings;
use duplex_transport::frame::Control;
use duplex_transport::{Driver, Error, OpeningState};

use super::TransitionCall;
use crate::channel::session::Session;
use crate::endpoint::{AckControl, Commit, SessionProposal};

impl<P: Peer, D: Driver> TransitionCall<'_, P, D> {
    pub(super) fn commit_session(
        &self,
        control: &AckControl,
        proposal: &SessionProposal,
    ) -> Commit {
        if let Some(monitor) = &self.channel.lifecycle.monitor
            && self.is_decision()
        {
            monitor.set_phase(OpeningState::PreparedAck);
        }

        let Some(transport) = self
            .channel
            .transport
            .upgrade()
            .filter(|_| self.is_decision())
        else {
            return Commit::Stale;
        };
        let permit = transport.reserve_write();
        // The driver can end or replace the attempt while reporting its queue depth.
        let Some(id) = self.decision_id() else {
            return Commit::Stale;
        };
        let Some(permit) = permit else {
            return Commit::WaitForCapacity;
        };
        let session = Session {
            core: control.core,
            protocol: control.protocol,
            codec: proposal.codec.clone(),
        };
        let ack = Self::create_ack(id, control);
        let target = FrameSettings {
            connection: None,
            bundle: self.channel.settings.bundle,
            minor: control.core.minor,
            limit: usize::MAX,
        };
        let result = permit.write(
            target,
            |frames| frames.write_control(&ack),
            || {
                self.channel.lifecycle.activate(
                    control.connection,
                    session,
                    proposal.deprecation.clone(),
                    proposal.detail.0.clone(),
                )
            },
        );

        match result {
            Ok(effects) => {
                self.used.set(true);
                self.channel.apply(effects);

                Commit::Installed
            }
            Err(Error::ChannelEnd(_)) => Commit::Stale,
            Err(_) => Commit::EncodingFailure,
        }
    }

    pub(super) fn create_ack(id: u32, control: &AckControl) -> Control {
        Control::Ack {
            id,
            connection: control.connection,
            core: control.core,
            protocol: control.protocol,
            fingerprint: control.fingerprint,
            deprecation: control.deprecation.clone(),
            payload: control.payload.clone(),
        }
    }
}
