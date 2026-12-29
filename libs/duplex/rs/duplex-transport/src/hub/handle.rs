use std::rc::{Rc, Weak};

use super::HubState;

#[derive(Clone)]
pub struct Hub(Rc<HubState>);

thread_local! {
    static CURRENT: Rc<HubState> = Rc::new_cyclic(|this| HubState::new(Weak::clone(this)));
}

impl Hub {
    #[must_use]
    pub fn current() -> Self {
        Self(CURRENT.with(Rc::clone))
    }

    #[must_use]
    pub fn transport_count(&self) -> usize {
        self.0.transport_count()
    }

    #[must_use]
    pub fn incoming_count(&self) -> usize {
        self.0.incoming_count()
    }

    pub(crate) fn state(&self) -> &Rc<HubState> {
        &self.0
    }
}
