use std::pin::Pin;
use std::task::{Context, Poll};

use futures_util::{Sink, SinkExt, Stream, StreamExt};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::error::ProtocolError;
use tokio_tungstenite::tungstenite::{Bytes, Error, Message};

pub(super) enum SendFailure {
    Disconnect,
    Overload,
    Write,
    Flush,
}

impl SendFailure {
    fn classify(error: &Error, operation: Self) -> Self {
        match error {
            Error::ConnectionClosed
            | Error::AlreadyClosed
            | Error::Protocol(ProtocolError::SendAfterClosing) => Self::Disconnect,
            Error::WriteBufferFull(_) | Error::Capacity(_) => Self::Overload,
            _ => operation,
        }
    }
}

// SplitSink can defer start_send until poll_flush. Classify the error before splitting.
pub(super) struct Socket<S>(pub(super) WebSocketStream<S>);

impl<S: AsyncRead + AsyncWrite + Unpin> Stream for Socket<S> {
    type Item = Result<Message, Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_next_unpin(cx)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> Sink<Bytes> for Socket<S> {
    type Error = SendFailure;

    fn poll_ready(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        // Tungstenite polls a flush here if an earlier write would have blocked.
        self.0
            .poll_ready_unpin(cx)
            .map_err(|error| SendFailure::classify(&error, SendFailure::Flush))
    }

    fn start_send(mut self: Pin<&mut Self>, batch: Bytes) -> Result<(), Self::Error> {
        self.0
            .start_send_unpin(Message::Binary(batch))
            .map_err(|error| SendFailure::classify(&error, SendFailure::Write))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.0
            .poll_flush_unpin(cx)
            .map_err(|error| SendFailure::classify(&error, SendFailure::Flush))
    }

    fn poll_close(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.0
            .poll_close_unpin(cx)
            .map_err(|_| SendFailure::Disconnect)
    }
}

#[cfg(test)]
#[path = "tests/socket.rs"]
mod tests;
