use duplex_transport::StartError;
use wasm_bindgen::JsValue;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum HostError<E> {
    #[error("channel {0} has more than one port")]
    DuplicateChannel(u32),
    #[error("channel {0} reuses the port of another channel")]
    DuplicatePort(u32),
    #[error("could not create a message channel: {0:?}")]
    Channel(JsValue),
    #[error("host setup failed: {0}")]
    Setup(E),
    #[error("could not transfer the ports to the worker: {0:?}")]
    Transfer(JsValue),
    #[error(transparent)]
    Start(StartError),
}
