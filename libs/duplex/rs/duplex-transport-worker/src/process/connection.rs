use duplex_core::ErrorCode;
use duplex_transport::{Driver, Transport};

pub const TRANSPORT: &str = "stdio";

/// The pipes close when the owner exits, even if a channel still exists.
pub(super) struct Connection<D: Driver>(pub(super) Transport<D>);

impl<D: Driver> Drop for Connection<D> {
    fn drop(&mut self) {
        if self.0.end_reason().is_none() {
            self.0
                .downgrade()
                .handle_disconnect_with_reason(ErrorCode::ClosedChannel);
        }
    }
}
