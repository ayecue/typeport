use std::cell::Cell;

use duplex_channel::endpoint::{Completion, RefuseControl, Transition};
use duplex_core::{Peer, ProviderSide};

#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingControl {
    Listen,
    Refuse(u32),
}

/// The last control this listener requested, which may still wait for writer capacity.
#[derive(Default)]
pub(super) struct ListenerOutput(Cell<Option<PendingControl>>);

impl ListenerOutput {
    pub(super) fn listen<P: Peer<Side = ProviderSide>>(&self, transition: &Transition<'_, P>) {
        self.0.set(Some(PendingControl::Listen));
        transition.listen();
    }

    pub(super) fn refuse<P: Peer<Side = ProviderSide>>(
        &self,
        transition: &Transition<'_, P>,
        open_id: u32,
        control: RefuseControl,
    ) {
        if !transition.is_current() {
            return;
        }

        // A driver can deliver a repeat of this Open during the capacity check.
        self.0.set(Some(PendingControl::Refuse(open_id)));
        transition.refuse(control);
    }

    pub(super) fn is_refusing<P: Peer<Side = ProviderSide>>(
        &self,
        transition: &Transition<'_, P>,
        open_id: u32,
    ) -> bool {
        self.0.get() == Some(PendingControl::Refuse(open_id)) && transition.has_pending_output()
    }

    /// Cancels a `Listen` that a claim supersedes. A waiting `Refuse` is still sent.
    pub(super) fn cancel_listen<P: Peer<Side = ProviderSide>>(
        &self,
        transition: &Transition<'_, P>,
        completion: &Completion,
    ) {
        if self.0.get() == Some(PendingControl::Listen) && transition.has_pending_output() {
            self.0.set(None);
            completion.cancel_output();
        }
    }
}
