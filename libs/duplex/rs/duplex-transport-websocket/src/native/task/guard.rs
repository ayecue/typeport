use duplex_transport::{Driver, WeakTransport};

/// Tokio isolates task panics. A cancelled reader or sender must still release its sibling.
pub(super) struct TaskGuard<'a, D: Driver>(pub(super) &'a WeakTransport<D>);

impl<D: Driver> Drop for TaskGuard<'_, D> {
    fn drop(&mut self) {
        if self
            .0
            .upgrade()
            .is_some_and(|transport| transport.end_reason().is_none())
        {
            self.0.handle_disconnect();
        }
    }
}
