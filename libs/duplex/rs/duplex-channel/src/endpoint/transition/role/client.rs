use duplex_core::{ClientSide, ErrorCode, Peer};

use crate::endpoint::{FailureDetail, OpenControl, SessionProposal, Transition};

pub(crate) trait ClientHost {
    fn open(&self, control: &OpenControl<'_>);
    fn install(&self, proposal: SessionProposal);
    fn fail(&self, reason: ErrorCode, detail: FailureDetail);
}

impl<P: Peer<Side = ClientSide>> Transition<'_, P> {
    pub fn open(&self, control: &OpenControl<'_>) {
        self.host.open(control);
    }

    /// Installs the session described by the current `Ack`.
    pub fn install(&self, proposal: SessionProposal) {
        self.host.install(proposal);
    }

    /// Ends the channel. Only an `Ack` authorizes a final `Close`, sent to its connection.
    pub fn fail(&self, reason: ErrorCode, detail: FailureDetail) {
        self.host.fail(reason, detail);
    }
}
