use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use duplex_transport::Transport;
use duplex_transport_http::{RequestHeaders, TransportClaim, TransportId};
use hyper::StatusCode;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

use crate::server::Server;
use crate::server::cors::Cors;
use crate::session::Session;
use crate::{DownstreamMode, HttpDriver, HttpOptions, RECEIVED_HEADER, TRANSPORT_HEADER};

pub struct RouteFixture<M: DownstreamMode> {
    pub server: Rc<Server<M>>,
    pub client: Rc<Session>,
    pub transport: Transport<HttpDriver<M>>,
    id: TransportId,
}

impl<M: DownstreamMode> RouteFixture<M> {
    pub fn new() -> Self {
        let slot = Rc::new(RefCell::new(None));
        let configured = slot.clone();
        let server = Rc::new(Server {
            prepare: Box::new(|driver| {
                Transport::prepare(driver, duplex_transport::TransportOptions::default())
            }),
            options: HttpOptions {
                max_backlog: 20,
                ..HttpOptions::default()
            },
            cors: Cors::new(None, None),
            buffers: RefCell::default(),
            clients: RefCell::default(),
            configure: Box::new(move |t| {
                configured.replace(Some(t.clone()));

                Ok(Box::new(()))
            }),
            closed: Cell::new(false),
        });
        let (id, client) = server.open().unwrap();

        Self {
            server,
            client,
            transport: slot.take().unwrap(),
            id,
        }
    }

    pub fn request(&self, sequence: u64) -> RequestHeaders {
        RequestHeaders {
            transport: TransportClaim::Transport(self.id),
            last_batch: sequence,
            has_acknowledgement: true,
        }
    }

    pub fn overload(&self) {
        assert!(!self.client.send(&[0; 21]));
    }

    pub fn overload_on_receive(&self, index: usize) -> Rc<Cell<usize>> {
        let count = Rc::new(Cell::new(0));
        let calls = Rc::clone(&count);
        let client = Rc::downgrade(&self.client);

        self.client.connect(
            Box::new(move |_| {
                calls.update(|value| value + 1);
                if calls.get() == index {
                    assert!(!client.upgrade().unwrap().send(&[0; 21]));
                }
            }),
            Box::new(|| {}),
            Box::new(|| {}),
        );

        count
    }

    pub fn overload_on_progress(&self) {
        let client = Rc::downgrade(&self.client);

        self.client.connect(
            Box::new(|_| {}),
            Box::new(|| {}),
            Box::new(move || {
                assert!(!client.upgrade().unwrap().send(&[0; 21]));
            }),
        );
        assert!(self.client.send(&[1]));
    }

    pub async fn start_post(&self, length: usize, sequence: u64) -> DuplexStream {
        let server = Rc::clone(&self.server);
        let (mut output, input) = tokio::io::duplex(1024);
        let id = self.id.to_header();
        let headers = format!(
            "POST /duplex HTTP/1.1\r\nHost: localhost\r\n{TRANSPORT_HEADER}: {}\r\n{RECEIVED_HEADER}: {sequence}\r\nContent-Length: {length}\r\n\r\n",
            id.to_str().unwrap()
        );

        tokio::task::spawn_local(async move {
            let service = service_fn(move |request| Rc::clone(&server).handle(request));
            let _ = http1::Builder::new()
                .serve_connection(TokioIo::new(input), service)
                .await;
        });
        output.write_all(headers.as_bytes()).await.unwrap();

        output
    }

    pub async fn post(&self, body: &[u8]) -> StatusCode {
        let mut output = self.start_post(body.len(), 0).await;

        output.write_all(body).await.unwrap();

        Self::read_status(output).await
    }

    pub async fn read_status(output: DuplexStream) -> StatusCode {
        let mut line = String::new();

        tokio::time::timeout(
            Duration::from_secs(1),
            BufReader::new(output).read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();

        line.split_whitespace().nth(1).unwrap().parse().unwrap()
    }
}
