use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_http::{DownstreamMode, HttpDriver, HttpOptions, LongPoll};
use duplex_core::{ErrorCode, Role};
use duplex_provider::Provider;
use duplex_provider_driver_http::{HttpOptions as ServerOptions, HttpServer};
use duplex_relay::{Relay, RelayError};
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, Submission, Transport};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;

pub struct Fixture;

struct Scope(Rc<Cell<usize>>);

impl Drop for Scope {
    fn drop(&mut self) {
        self.0.update(|n| n - 1);
    }
}

impl Fixture {
    fn check_untracked<D: Driver>(transport: &Transport<D>, role: Role) {
        assert_eq!(D::STREAM_WINDOW, 16_384);

        let result = Relay::try_spawn_channel(transport, 7, role, |_| panic!("unexpected port"));

        assert!(matches!(result, Err(RelayError::UntrackedDriver)));
        assert!(!transport.has_channel(7, role));
    }

    pub fn run(task: impl Future<Output = ()>) {
        LocalRuntime::run(async { timeout(Duration::from_secs(5), task).await.unwrap() });
    }

    pub async fn check_mode<M: DownstreamMode>() {
        let count = Rc::new(Cell::new(0));
        let scopes = Rc::clone(&count);
        let server = HttpServer::<M>::bind("127.0.0.1:0", ServerOptions::default(), move |t| {
            Self::check_untracked(t, Role::Provider);

            let mut provider =
                Provider::<Calculator, _>::new(t, ChannelOptions::without_health_checks());

            Adder.attach(&mut provider);

            let channel = provider.listen().unwrap();

            scopes.update(|n| n + 1);

            Ok::<_, ()>((channel, Scope(Rc::clone(&scopes))))
        })
        .await
        .unwrap();
        let url = format!("http://{}/duplex?test=1", server.local_addr());
        let driver = HttpDriver::<M>::new(HttpOptions::new(url)).unwrap();

        assert_eq!(driver.transport_name(), M::TRANSPORT);

        let owner = Transport::prepare(driver, duplex_transport::TransportOptions::default());

        Self::check_untracked(owner.transport(), Role::Client);

        let user =
            Client::<User, _>::new(owner.transport(), ChannelOptions::without_health_checks())
                .connect()
                .unwrap();

        tokio::task::yield_now().await;
        assert_eq!(count.get(), 0);
        assert!(!owner.transport().driver().is_writable());

        let transport = owner.start().unwrap();

        for i in 0..5 {
            assert_eq!(user.send(&Add { a: 20, b: i }).unwrap().await, Ok(20 + i));
        }

        assert_eq!(count.get(), 1);
        assert!(transport.drain().await.is_err());
        drop(server);
        assert_eq!(count.get(), 0);
        user.close_event().await;
        assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
    }

    pub async fn check_acknowledgements<M: DownstreamMode>() {
        let session = Rc::new(Cell::new(None));
        let slot = Rc::clone(&session);
        let options = ServerOptions {
            max_backlog: 3, // One byte each for the length, sequence and batch.
            ..ServerOptions::default()
        };
        let server = HttpServer::<M>::bind("127.0.0.1:0", options, move |t| {
            assert!(slot.replace(Some(t.clone())).is_none());

            Ok::<_, ()>(())
        })
        .await
        .unwrap();
        let url = format!("http://{}/duplex", server.local_addr());
        let client = Self::start::<M>(HttpOptions::new(url));

        while !client.driver().is_writable() {
            assert_eq!(client.end_reason(), None);
            tokio::task::yield_now().await;
        }

        let provider = session.take().unwrap();
        let driver = provider.driver();

        driver.pause();
        assert!(matches!(
            client.driver().submit(vec![43].into(), 2),
            Submission::Untracked
        ));

        // The serialized POST is still in flight. Only the next GET can advance the peer cursor.
        for sequence in 1..=2 {
            assert!(matches!(
                driver.submit(vec![44].into(), sequence),
                Submission::Untracked
            ));

            assert_eq!(driver.record_capacity().unwrap().available, 0);
            while driver.record_capacity().unwrap().available == 0 {
                assert_eq!(client.end_reason(), None);
                assert_eq!(provider.end_reason(), None);
                tokio::task::yield_now().await;
            }

            assert_eq!(client.driver().queued_bytes(), 2);
        }

        driver.resume();
        while !client.driver().is_writable() {
            assert_eq!(client.end_reason(), None);
            tokio::task::yield_now().await;
        }
    }

    pub async fn start_stream<M: DownstreamMode>()
    -> (Transport<HttpDriver<M>>, TcpListener, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/duplex", listener.local_addr().unwrap());
        let transport = Self::start::<M>(HttpOptions::new(url));
        let (mut socket, _) = listener.accept().await.unwrap();

        Self::read_post(&mut socket).await;
        socket.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\nduplex-transport: 0123456789abcdef0123456789abcdef\r\n\r\n").await.unwrap();
        drop(socket);

        let socket = Self::accept_stream::<M>(&listener, 0).await;

        (transport, listener, socket)
    }

    async fn accept_stream<M: DownstreamMode>(listener: &TcpListener, cursor: u64) -> TcpStream {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();

            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }

            let headers = std::str::from_utf8(&request).unwrap();

            assert!(headers.contains("duplex-transport: 0123456789abcdef0123456789abcdef\r\n"));
            assert!(headers.contains(&format!("duplex-received: {cursor}\r\n")));

            // An empty acknowledgement can race the next GET.
            if headers.starts_with("POST ") {
                assert_ne!(cursor, 0);
                socket
                    .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
                continue;
            }

            assert!(headers.starts_with(&format!("GET /duplex{} ", M::MODE.suffix())));

            return socket;
        }
    }

    pub async fn check_duplicate_stream<M: DownstreamMode>(content_type: &str, body: &[u8]) {
        let (transport, listener, mut first) = Self::start_stream::<M>().await;
        let headers = format!(
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );

        first.write_all(headers.as_bytes()).await.unwrap();
        first.write_all(body).await.unwrap();
        drop(first);

        let mut next = Self::accept_stream::<M>(&listener, 1).await;

        next.write_all(headers.as_bytes()).await.unwrap();
        next.write_all(body).await.unwrap();
        drop(next);
        assert_eq!(
            Self::wait_for_end(&transport).await,
            ErrorCode::ConnectionLoss
        );
    }

    pub async fn read_post(stream: impl AsyncRead + Unpin) {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();

        loop {
            assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
            if line.ends_with("\r\n\r\n") {
                break;
            }
        }

        assert!(line.starts_with("POST /duplex HTTP/1.1"));
        assert!(line.contains("duplex-received: 0\r\n"));
        assert!(!line.contains("duplex-transport:"));
        assert!(line.contains("content-type: application/octet-stream"));

        let mut record = [0; 2];

        reader.read_exact(&mut record).await.unwrap();
        assert_eq!(record, [1, 42]);
    }

    pub fn start<M: DownstreamMode>(options: HttpOptions) -> Transport<HttpDriver<M>> {
        let transport = Transport::prepare(
            HttpDriver::new(options).unwrap(),
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap();

        assert!(matches!(
            transport.driver().submit(vec![42].into(), 1),
            Submission::Untracked
        ));
        assert_eq!(transport.driver().queued_bytes(), 2);
        assert!(!transport.driver().is_writable());

        transport
    }

    pub async fn wait_for_end<M: DownstreamMode>(
        transport: &Transport<HttpDriver<M>>,
    ) -> ErrorCode {
        loop {
            if let Some(reason) = transport.end_reason() {
                assert_eq!(transport.driver().queued_bytes(), 0);

                return reason;
            }

            tokio::task::yield_now().await;
        }
    }

    pub async fn check_tls(name: &str, trust: bool, accepted: bool) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let certificate = rcgen::generate_simple_self_signed(vec![name.to_owned()]).unwrap();
        let key = PrivatePkcs8KeyDer::from(certificate.signing_key.serialize_der());
        let cert = certificate.cert.der().clone();
        #[allow(
            deprecated,
            reason = "match the HTTP client's explicit workspace ring backend"
        )]
        let provider = tokio_rustls::rustls::crypto::ring::default_provider();
        let config = ServerConfig::builder_with_provider(provider.into())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert.clone()], key.into())
            .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let mut options =
            HttpOptions::new(format!("https://{}/duplex", listener.local_addr().unwrap()));

        if trust {
            options.additional_roots.push(cert.to_vec());
        }

        let transport = Self::start::<LongPoll>(options);
        let (socket, _) = listener.accept().await.unwrap();
        let tls = acceptor.accept(socket).await;

        if accepted {
            let mut stream = tls.unwrap();

            Self::read_post(&mut stream).await;
            stream
                .write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
            assert_eq!(Self::wait_for_end(&transport).await, ErrorCode::Overload);
        } else {
            assert!(tls.is_err());
            assert_eq!(
                Self::wait_for_end(&transport).await,
                ErrorCode::ConnectionLoss
            );
        }
    }
}
