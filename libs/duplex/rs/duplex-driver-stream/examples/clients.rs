//! Loopback server for `pnpm --filter @typeport/duplex-core bench:clients`.
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, Driver, Security, SecurityRole, Transport};
use duplex_driver_stream::StreamDriver;
use duplex_test_support::fixtures::calculator_client::{Confirm, Log, User};
use duplex_test_support::fixtures::calculator_provider::{
    Calculator, Count, Log as IncomingLog, Phase, Progress,
};
use duplex_test_support::fixtures::count_to;
use duplex_test_support::local::run_local;
use tokio::net::{TcpListener, TcpStream};
use tokio::task;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};

const CLIENT_IDENTITY: [u8; 32] = [1; 32];
const SERVER_IDENTITY: [u8; 32] = [2; 32];

enum Encryption {
    Off,
    Noise,
    Tls(TlsAcceptor),
}

impl Encryption {
    fn from_env() -> Self {
        match std::env::var("ENCRYPTION").as_deref() {
            Ok("noise") => Self::Noise,
            Ok("tls") => Self::Tls(Self::create_acceptor()),
            _ => Self::Off,
        }
    }

    #[expect(
        deprecated,
        reason = "the benchmark needs no post-quantum key exchange"
    )]
    fn create_acceptor() -> TlsAcceptor {
        let folder = std::env::var("TLS_CREDENTIALS").unwrap();
        let certificate =
            CertificateDer::from_pem_file(Path::new(&folder).join("cert.pem")).unwrap();
        let key = PrivateKeyDer::from_pem_file(Path::new(&folder).join("key.pem")).unwrap();
        let provider = Arc::new(ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certificate], key)
            .unwrap();

        TlsAcceptor::from(Arc::new(config))
    }

    async fn accept(&self, socket: TcpStream) -> std::io::Result<Transport<StreamDriver>> {
        match self {
            Self::Off => StreamDriver::from_tcp(socket),
            Self::Noise => {
                socket.set_nodelay(true)?;
                let (reader, writer) = socket.into_split();
                let security = Security::new(SecurityRole::Responder)
                    .with_identity(SERVER_IDENTITY)
                    .with_pinned_keys(vec![Security::derive_public_key(CLIENT_IDENTITY)]);
                Ok(StreamDriver::create_secure_transport(
                    reader, writer, security,
                ))
            }
            Self::Tls(acceptor) => {
                socket.set_nodelay(true)?;
                let (reader, writer) = tokio::io::split(acceptor.accept(socket).await?);
                Ok(StreamDriver::create_named_transport("tcp", reader, writer))
            }
        }
    }
}

async fn serve(transport: Transport<StreamDriver>, mode: &str) {
    let options = ChannelOptions::without_health_checks();
    if mode == "notifications" {
        let channel = Rc::new(Channel::<Calculator, _>::new(&transport, options));
        let weak = Rc::downgrade(&channel);
        let reply = Progress {
            phase: Phase::Active,
            done_share: None,
            steps: Cow::Borrowed(&[]),
            counts: BTreeMap::new(),
            note: None,
            eta: None,
        };
        channel.subscribe::<IncomingLog>(move |_, _| {
            weak.upgrade().unwrap().send(&reply).unwrap();
        });
        channel.close_event().await;
        return;
    }
    if matches!(mode, "streams" | "send-all") {
        let channel = Channel::<Calculator, _>::new(&transport, options);
        let send_all = mode == "send-all";
        channel.handle(move |count: Count, responder, _| {
            if send_all {
                task::spawn_local(async move {
                    let mut items = responder.start(Phase::Active);
                    if items.send_all(1..=count.to).await.is_ok() {
                        items.end((1..=u64::from(count.to)).sum());
                    }
                });
            } else {
                task::spawn_local(count_to(count.to, Phase::Active, responder));
            }
        });
        channel.close_event().await;
        return;
    }

    // As in the single-connection benchmark, the TCP caller sends Confirm
    // from the Calculator peer. The accepting socket hosts the User peer.
    let channel = Rc::new(Channel::<User, _>::new(&transport, options));
    if mode == "borrowed" {
        channel
            .handle_ref::<Confirm>(|request, response, _| {
                response.respond(request.question.ends_with('?'));
            })
            .unwrap();
    } else {
        let weak = Rc::downgrade(&channel);
        channel.handle(move |request: Confirm<'static>, response, _| {
            if request.question == "pause?" {
                let user = weak.upgrade().unwrap();
                let log = Log {
                    text: "x".repeat(3 << 20).into(),
                };
                for _ in 0..3 {
                    user.send(&log).unwrap();
                }
                task::spawn_local(async move {
                    loop {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        let queued = user.driver().queued_bytes();
                        println!("queued {queued}");
                        if queued == 0 || user.close_reason().is_some() {
                            break;
                        }
                    }
                });
            }
            response.respond(request.question.ends_with('?'));
        });
    }
    channel.close_event().await;
}

fn main() {
    let mode: Rc<str> = std::env::args().nth(1).unwrap_or_default().into();
    let encryption = Rc::new(Encryption::from_env());
    run_local(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        println!("port {}", listener.local_addr().unwrap().port());
        loop {
            let (socket, _) = listener.accept().await.unwrap();
            let mode = Rc::clone(&mode);
            let encryption = Rc::clone(&encryption);
            task::spawn_local(async move {
                let transport = encryption.accept(socket).await.unwrap();
                serve(transport, &mode).await;
            });
        }
    });
}
