use std::io;

use duplex_transport::PreparedTransport;
use tokio::net::{TcpStream, ToSocketAddrs};

use crate::{ClientStream, StreamDriver, StreamOptions};

impl ClientStream {
    pub async fn connect(
        address: impl ToSocketAddrs,
        options: impl Into<StreamOptions>,
    ) -> io::Result<PreparedTransport<StreamDriver<Self>>> {
        Self::prepare_tcp(TcpStream::connect(address).await?, options)
    }
}
