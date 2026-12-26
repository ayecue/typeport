use std::any::Any;
use std::rc::Rc;

/// A value that a role attaches to a connection state. The channel never reads it and
/// releases it with that state, outside any borrow.
#[derive(Clone, Default)]
pub(crate) struct RoleDetail(Option<Rc<dyn Any>>);

impl RoleDetail {
    fn new<T: 'static>(value: T) -> Self {
        Self(Some(Rc::new(value)))
    }

    pub(crate) fn downcast<T: 'static>(&self) -> Option<&T> {
        self.0.as_deref()?.downcast_ref()
    }
}

/// The value a role attaches to an active session, such as a decoded acknowledgment.
#[derive(Clone, Default)]
pub struct SessionDetail(pub(crate) RoleDetail);

impl SessionDetail {
    pub fn new<T: 'static>(value: T) -> Self {
        Self(RoleDetail::new(value))
    }
}

/// The value a role attaches to a failed attempt, such as a decoded refusal.
#[derive(Clone, Default)]
pub struct FailureDetail(pub(crate) RoleDetail);

impl FailureDetail {
    pub fn new<T: 'static>(value: T) -> Self {
        Self(RoleDetail::new(value))
    }
}
