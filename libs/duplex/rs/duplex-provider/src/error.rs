use duplex_channel::AttachError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ListenError {
    #[error(transparent)]
    Attach(#[from] AttachError),
    #[error("invalid migration graph: {0}")]
    InvalidMigration(&'static str),
    #[error("the protocol's handshake declaration is inconsistent")]
    InvalidHandshake,
}
