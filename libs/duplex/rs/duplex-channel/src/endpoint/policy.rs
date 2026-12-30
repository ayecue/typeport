use duplex_core::Peer;

use super::{DeferredInput, FailureDetail, Input, Transition};

/// What the endpoint does after its active session ends without a local close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Continuation {
    Close,
    Restart,
}

/// The connection policy for one endpoint. All calls may be reentrant.
pub trait EndpointPolicy<P: Peer>: 'static {
    /// Read once during attachment. The channel sends it in every `Open` and accepts only a
    /// matching `Ack` or `Refuse`. A role without an outgoing `Open` has none.
    fn initial_id(&self) -> u32 {
        0
    }

    /// Read once during attachment.
    fn continuation(&self) -> Continuation {
        Continuation::Close
    }

    /// Called after attachment and after each restart, unless input already advanced the state.
    fn start(&self, transition: &Transition<'_, P>);
    /// The input and transition expire when this call returns. Retain only owned data and a `Completion`.
    fn receive(&self, transition: &Transition<'_, P>, input: Input<'_>);
    /// Input that arrived while the previous session was ending. No transition is available yet.
    fn defer(&self, _input: DeferredInput) {}
    /// Called once the previous session has ended. `receive` gets the returned input before the
    /// endpoint restarts.
    fn take_deferred(&self) -> Option<DeferredInput> {
        None
    }

    fn check(&self, _transition: &Transition<'_, P>, _threshold: usize) {}
    /// A one-shot completion or writer capacity is available. Recheck the transition after callbacks.
    fn resume(&self, _transition: &Transition<'_, P>) {}
    fn create_core_mismatch_detail(&self, _peer_core: u8) -> Option<FailureDetail> {
        None
    }

    /// The attempt or session was invalidated and its capacity request cleared before this call.
    fn retire(&self) {}
    /// The endpoint closed permanently. Release deferred input.
    fn detach(&self) {}
}
