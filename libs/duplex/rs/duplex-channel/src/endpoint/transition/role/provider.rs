use duplex_core::{Peer, ProviderSide};

use crate::endpoint::{AckControl, Commit, Completion, RefuseControl, SessionProposal, Transition};

pub(crate) trait ProviderHost {
    fn has_pending_output(&self) -> bool;
    fn is_claimed(&self) -> bool;
    fn listen(&self);
    fn claim(&self) -> Option<Completion>;
    fn replay(&self, control: &AckControl);
    fn refuse(&self, control: RefuseControl);
    fn has_capacity(&self) -> bool;
    fn request_capacity(&self);
    fn random_bytes(&self) -> Option<[u8; 16]>;
    fn commit(&self, control: &AckControl, proposal: &SessionProposal) -> Commit;
}

impl<P: Peer<Side = ProviderSide>> Transition<'_, P> {
    /// Whether an earlier input is claimed and undecided.
    pub fn is_claimed(&self) -> bool {
        self.host.is_claimed()
    }

    /// Whether the last `Listen` or `Refuse` still waits for writer capacity.
    pub fn has_pending_output(&self) -> bool {
        self.host.has_pending_output()
    }

    pub fn listen(&self) {
        self.host.listen();
    }

    /// Claims the current `Open`. Claim it before decoding or calling application code.
    pub fn claim(&self) -> Option<Completion> {
        self.host.claim()
    }

    pub fn replay(&self, control: &AckControl) {
        self.host.replay(control);
    }

    /// Refuses the claimed `Open` during a resume, otherwise the current one.
    pub fn refuse(&self, control: RefuseControl) {
        self.host.refuse(control);
    }

    pub fn has_capacity(&self) -> bool {
        self.host.has_capacity()
    }

    /// Call only after saving an unfinished decision. A waiting application consumes no grant.
    pub fn request_capacity(&self) {
        self.host.request_capacity();
    }

    pub fn random_bytes(&self) -> Option<[u8; 16]> {
        self.host.random_bytes()
    }

    /// Installs the session between storage commit and submission. A driver can deliver a
    /// reply before this returns, so publish replay data for `control` first.
    pub fn commit(&self, control: &AckControl, proposal: &SessionProposal) -> Commit {
        self.host.commit(control, proposal)
    }
}
