use duplex_core::ProviderSide;
use duplex_transport::{PreparedTransport, RoleAttachment};
use duplex_transport_stream::{StreamDriver, StreamFamily, StreamOptions};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

use crate::Acceptor;

#[derive(Clone, Copy)]
pub struct ProviderStream;

impl RoleAttachment for ProviderStream {
    type Side = ProviderSide;
    type TransportKind = StreamFamily;
}

impl ProviderStream {
    pub async fn accept(
        acceptor: &Acceptor,
        options: impl Into<StreamOptions>,
    ) -> std::io::Result<PreparedTransport<StreamDriver<Self>>> {
        let (stream, _) = acceptor.accept().await;

        Self::prepare_tcp(stream, options)
    }

    pub fn prepare(
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
        options: impl Into<StreamOptions>,
    ) -> PreparedTransport<StreamDriver<Self>> {
        StreamDriver::prepare(Self, reader, writer, options)
    }

    pub fn prepare_tcp(
        stream: TcpStream,
        options: impl Into<StreamOptions>,
    ) -> std::io::Result<PreparedTransport<StreamDriver<Self>>> {
        StreamDriver::prepare_tcp(Self, stream, options)
    }

    #[cfg(feature = "stdio")]
    pub fn prepare_stdio(
        options: impl Into<StreamOptions>,
    ) -> PreparedTransport<StreamDriver<Self>> {
        StreamDriver::prepare_stdio(Self, options)
    }

    #[cfg(feature = "stdio")]
    pub fn prepare_reserved_stdio(
        options: impl Into<StreamOptions>,
    ) -> std::io::Result<PreparedTransport<StreamDriver<Self>>> {
        StreamDriver::prepare_reserved_stdio(Self, options)
    }
}

#[cfg(test)]
#[path = "tests/driver.rs"]
mod tests;
