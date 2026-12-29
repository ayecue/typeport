use duplex_transport::{Driver, WeakTransport};

/// Tokio isolates task panics. A cancelled reader or writer must still release its sibling.
pub(super) struct Task<'a, D: Driver>(pub(super) &'a WeakTransport<D>);

impl<D: Driver> Drop for Task<'_, D> {
    fn drop(&mut self) {
        if self
            .0
            .upgrade()
            .is_some_and(|owner| owner.end_reason().is_none())
        {
            self.0.handle_disconnect();
        }
    }
}
