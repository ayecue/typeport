use duplex_core::ClientSide;
use duplex_transport::{PreparedTransport, RoleAttachment};
use duplex_transport_stream::{StreamDriver, StreamFamily, StreamOptions};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

#[derive(Clone, Copy)]
pub struct ClientStream;

impl RoleAttachment for ClientStream {
    type Side = ClientSide;
    type TransportKind = StreamFamily;
}

impl ClientStream {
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
