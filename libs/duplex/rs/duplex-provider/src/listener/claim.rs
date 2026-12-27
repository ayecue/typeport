use std::cell::{Cell, RefCell};
use std::rc::Rc;

use duplex_channel::endpoint::{Completion, Transition};
use duplex_core::{Peer, Protocol, ProviderSide};

use crate::handshake::{Acceptance, Candidate, HandshakeOutcome};

/// The claimed `Open` and the work that remains to complete it. The channel decides whether
/// the claim is current.
pub(super) struct Claim<Pr: Protocol> {
    open_id: Cell<u32>,
    work: Rc<RefCell<Option<Acceptance<Pr>>>>,
}

impl<Pr: Protocol> Default for Claim<Pr> {
    fn default() -> Self {
        Self {
            open_id: Cell::new(0),
            work: Rc::default(),
        }
    }
}

impl<Pr: Protocol> Claim<Pr> {
    pub(super) fn open_id(&self) -> u32 {
        self.open_id.get()
    }

    pub(super) fn matches<P: Peer<Side = ProviderSide>>(
        &self,
        transition: &Transition<'_, P>,
        open_id: u32,
    ) -> bool {
        transition.is_claimed() && self.open_id.get() == open_id
    }

    pub(super) fn begin<P: Peer<Side = ProviderSide>>(
        &self,
        transition: &Transition<'_, P>,
        open_id: u32,
    ) -> Option<Completion> {
        let completion = transition.claim()?;

        self.open_id.set(open_id);

        Some(completion)
    }

    /// Creates the callback that stores the application's decision. A stale one has no effect.
    pub(super) fn create_settlement(
        &self,
        completion: Completion,
        candidate: Candidate,
    ) -> impl FnOnce(HandshakeOutcome<Pr>) + 'static {
        let work = Rc::downgrade(&self.work);

        move |outcome| {
            if completion.is_current()
                && let Some(work) = work.upgrade()
            {
                work.replace(Some(Acceptance::Decision(candidate, outcome)));
                completion.resume();
            }
        }
    }

    pub(super) fn take_work(&self) -> Option<Acceptance<Pr>> {
        self.work.take()
    }

    pub(super) fn restore_work(&self, work: Acceptance<Pr>) {
        self.work.replace(Some(work));
    }
}
