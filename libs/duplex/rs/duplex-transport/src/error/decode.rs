#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeFailure {
    #[error("{0}")]
    Value(String),
    #[error("a message frame read as a control")]
    MessageAsControl,
    #[error("an acknowledgement of no connection")]
    EmptyConnection,
    #[error("a batch of no slices")]
    EmptyBatch,
    #[error("no error code {0}")]
    UnknownErrorCode(u32),
    #[error("the response didn't end")]
    ResponseEnd,
    #[error("the response ended without its start")]
    ResponseStart,
    #[error("an item of the response came before its start")]
    ResponseItemOrder,
    #[error("a packed item frame of no items")]
    EmptyItemPack,
    #[error("a malformed packed item frame")]
    MalformedItemPack,
}
