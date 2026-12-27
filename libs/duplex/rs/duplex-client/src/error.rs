use duplex_channel::AttachError;
use duplex_transport::Error;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConnectError {
    #[error(transparent)]
    Attach(#[from] AttachError),
    #[error("the handshake payload could not be encoded: {0}")]
    OpenPayload(Error),
}
