use duplex_core::ErrorCode;
use duplex_transport::{PreparedTransport, Transport};

use crate::{ProviderStream, StreamDriver};

pub(crate) struct Connection(Transport<StreamDriver<ProviderStream>>);

impl Connection {
    pub(crate) async fn serve<H, E>(
        owner: PreparedTransport<StreamDriver<ProviderStream>>,
        configure: impl FnOnce(&Transport<StreamDriver<ProviderStream>>) -> Result<H, E>,
    ) {
        let Ok(_handles) = configure(owner.transport()) else {
            return;
        };
        let Ok(transport) = owner.start() else {
            return;
        };
        let connection = Self(transport);

        connection.0.driver().disconnect_event().await;
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if self.0.end_reason().is_none() {
            self.0
                .downgrade()
                .handle_disconnect_with_reason(ErrorCode::ClosedChannel);
        }
    }
}
