use std::any::Any;
use std::fmt;
use std::future::ready;
use std::pin::Pin;

#[cfg(feature = "security")]
use duplex_transport::Security;
use duplex_transport::{DriverCapabilities, PreparedTransport, TransportOptions};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::{Bytes, Error, Message};

use super::WebSocketDriver;
use super::socket::{SendFailure, Socket};
use crate::{MessageLimits, WebSocketFamily};

pub(super) type BoxedReader = Pin<Box<dyn Stream<Item = Result<Bytes, ReadFailure>>>>;
pub(super) type BoxedWriter = Pin<Box<dyn Sink<Bytes, Error = Option<SendFailure>>>>;

pub(super) enum ReadFailure {
    Overflow,
    Connection,
}

/// A connected WebSocket that can be bound to one transport.
pub struct WebSocketConnection {
    pub(super) reader: BoxedReader,
    pub(super) writer: BoxedWriter,
    pub(super) limits: MessageLimits,
    pub(super) resource: Option<Box<dyn Any>>,
}

impl WebSocketConnection {
    /// The stream's own `WebSocketConfig` limits the memory used to reassemble fragments.
    /// Create it with [`MessageLimits::create_websocket_config`].
    pub fn from_stream<S>(stream: WebSocketStream<S>, limits: MessageLimits) -> Self
    where
        S: AsyncRead + AsyncWrite + Unpin + 'static,
    {
        let (writer, reader) = Socket(stream).split();
        let reader = reader
            .take_while(|message| ready(!matches!(message, Ok(Message::Close(_)))))
            .filter_map(|message| {
                ready(match message {
                    Ok(Message::Binary(batch)) => Some(Ok(batch)),
                    Ok(_) => None,
                    Err(Error::Capacity(_)) => Some(Err(ReadFailure::Overflow)),
                    Err(_) => Some(Err(ReadFailure::Connection)),
                })
            });

        Self {
            reader: Box::pin(reader),
            writer: Box::pin(writer.sink_map_err(Some)),
            limits,
            resource: None,
        }
    }

    /// Use one complete binary message per item. End `reader` on a WebSocket Close frame.
    /// Closing `writer` must send one. Only a `start_send` error identifies a failed write
    /// of the current batch. A readiness error disconnects before the sink accepts it.
    pub fn from_parts<E: 'static>(
        reader: impl Stream<Item = Result<Bytes, E>> + 'static,
        writer: impl Sink<Bytes> + 'static,
        limits: MessageLimits,
    ) -> Self {
        Self {
            reader: Box::pin(reader.map(|item| item.map_err(|_| ReadFailure::Connection))),
            writer: Box::pin(writer.sink_map_err(|_| None)),
            limits,
            resource: None,
        }
    }

    /// Retains `resource`, such as a host's connection permit, until the closing handshake finishes.
    #[must_use]
    pub fn with_resource(mut self, resource: impl Any) -> Self {
        self.resource = Some(Box::new(resource));

        self
    }

    pub fn limits(&self) -> MessageLimits {
        self.limits
    }

    pub fn prepare<R: DriverCapabilities<TransportKind = WebSocketFamily>>(
        self,
        roles: R,
        options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<R>> {
        WebSocketDriver::prepare(roles, self, options)
    }

    #[cfg(feature = "security")]
    pub fn prepare_with_security<R: DriverCapabilities<TransportKind = WebSocketFamily>>(
        self,
        roles: R,
        security: Security,
        options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<R>> {
        WebSocketDriver::prepare_with_security(roles, self, security, options)
    }
}

impl fmt::Debug for WebSocketConnection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WebSocketConnection")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}
