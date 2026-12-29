#[derive(Debug, thiserror::Error)]
#[error("a borrowed request handler must be registered before any other handler for this request")]
pub struct HandlerAlreadyRegistered;
