use std::io;
use std::net::SocketAddr;
use std::rc::Rc;

use duplex_core::Transport;
use duplex_tokio::Acceptor;
use tokio::net::{TcpListener, TcpStream, ToSocketAddrs};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::{self, JoinHandle};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{StatusCode, header};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use crate::driver::WebSocketDriver;
use crate::options::WebSocketOptions;

const READ_BUFFER_BYTES: usize = 16 * 1024;
const WRITE_BUFFER_BYTES: usize = 8 * 1024;

pub struct WebSocketServer {
    address: SocketAddr,
    transport_rx: UnboundedReceiver<Transport<WebSocketDriver>>,
    listen_task: JoinHandle<()>,
}

impl WebSocketServer {
    pub async fn bind(address: impl ToSocketAddrs, options: WebSocketOptions) -> io::Result<Self> {
        let listener = TcpListener::bind(address).await?;
        let address = listener.local_addr()?;
        let (transport_tx, transports) = mpsc::unbounded_channel();
        let listen_task = task::spawn_local(Self::listen(listener, Rc::new(options), transport_tx));

        Ok(Self {
            address,
            transport_rx: transports,
            listen_task,
        })
    }

    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.address
    }

    pub async fn accept(&mut self) -> Option<Transport<WebSocketDriver>> {
        self.transport_rx.recv().await
    }

    async fn listen(
        listener: TcpListener,
        options: Rc<WebSocketOptions>,
        transport_tx: UnboundedSender<Transport<WebSocketDriver>>,
    ) {
        let acceptor = Acceptor::new(listener);

        loop {
            let (stream, _) = acceptor.accept().await;

            task::spawn_local(Self::open(
                stream,
                Rc::clone(&options),
                transport_tx.clone(),
            ));
        }
    }

    async fn open(
        stream: TcpStream,
        options: Rc<WebSocketOptions>,
        transport_tx: UnboundedSender<Transport<WebSocketDriver>>,
    ) {
        if let Some(transport) = Self::perform_handshake(stream, &options).await {
            let _ = transport_tx.send(transport);
        }
    }

    #[expect(
        clippy::result_large_err,
        reason = "tungstenite's handshake callback returns its error response by value"
    )]
    pub async fn perform_handshake(
        stream: TcpStream,
        options: &WebSocketOptions,
    ) -> Option<Transport<WebSocketDriver>> {
        let _ = stream.set_nodelay(true);
        let config = WebSocketConfig::default()
            .read_buffer_size(READ_BUFFER_BYTES)
            .write_buffer_size(WRITE_BUFFER_BYTES)
            .max_message_size(Some(options.max_batch))
            .max_frame_size(Some(options.max_batch));
        let check = move |request: &Request, response: Response| {
            Self::check(options, request)
                .map(|()| response)
                .map_err(Self::create_refusal)
        };
        let socket = tokio_tungstenite::accept_hdr_async_with_config(stream, check, Some(config))
            .await
            .ok()?;
        let max_pending_bytes = options.max_pending_bytes;

        Some(Transport::new(|weak| {
            WebSocketDriver::new(socket, max_pending_bytes, weak)
        }))
    }

    fn check(options: &WebSocketOptions, request: &Request) -> Result<(), StatusCode> {
        if request.uri().path() != options.path {
            return Err(StatusCode::NOT_FOUND);
        }

        let header = |name| {
            request
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
        };

        if !options.allows_origin(header(header::ORIGIN), header(header::HOST)) {
            return Err(StatusCode::FORBIDDEN);
        }

        Ok(())
    }

    fn create_refusal(status: StatusCode) -> ErrorResponse {
        let mut response = ErrorResponse::new(None);

        *response.status_mut() = status;

        response
    }
}

impl Drop for WebSocketServer {
    fn drop(&mut self) {
        self.listen_task.abort();
    }
}
