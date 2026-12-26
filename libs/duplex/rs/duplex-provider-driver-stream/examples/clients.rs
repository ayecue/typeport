//! Loopback server for `pnpm --filter @typeport/duplex-core bench:clients`.
//! Use `ENCRYPTION=noise-signed` with `notifications` for the `tcp-user PORT secure` example.
#[cfg(test)]
#[path = "clients/tests.rs"]
mod tests;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use duplex_channel::{Channel, ChannelOptions, Responder};
use duplex_client::Client;
use duplex_client_driver_stream::ClientStream;
use duplex_provider::Provider;
use duplex_provider_driver_stream::{ProviderStream, StreamDriver, StreamOptions};
use duplex_test_support::fixtures::CalculatorStreams;
use duplex_test_support::fixtures::calculator_client::{Confirm, Log, User};
use duplex_test_support::fixtures::calculator_provider::{
    Calculator, Count, Log as IncomingLog, Phase, Progress,
};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{DriverRoles, Error, PreparedTransport, Security, SecurityRole};
use duplex_transport_stream::StreamFamily;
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
    Noise { sign_batches: bool },
    Tls(TlsAcceptor),
}

impl Encryption {
    fn from_env() -> Self {
        match std::env::var("ENCRYPTION").as_deref() {
            Ok("noise") => Self::Noise {
                sign_batches: false,
            },
            Ok("noise-signed") => Self::Noise { sign_batches: true },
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

    async fn prepare<R: DriverRoles<Family = StreamFamily>>(
        &self,
        socket: TcpStream,
        role: R,
    ) -> std::io::Result<PreparedTransport<StreamDriver<R>>> {
        let options = StreamOptions::default();

        match self {
            Self::Off => StreamDriver::prepare_tcp(role, socket, options),
            Self::Noise { sign_batches } => {
                let mut security = Security::new(SecurityRole::Responder)
                    .with_identity(SERVER_IDENTITY)
                    .with_pinned_keys(vec![Security::derive_public_key(CLIENT_IDENTITY)]);

                if *sign_batches {
                    security = security.with_batch_signatures();
                }

                StreamDriver::prepare_tcp(role, socket, options.with_security(security))
            }
            Self::Tls(acceptor) => {
                socket.set_nodelay(true)?;

                let (reader, writer) = tokio::io::split(acceptor.accept(socket).await?);

                Ok(StreamDriver::prepare_named(
                    role, "tcp", reader, writer, options,
                ))
            }
        }
    }

    async fn serve(&self, socket: TcpStream, mode: &str) -> std::io::Result<()> {
        if matches!(mode, "notifications" | "streams" | "send-all") {
            let owner = self.prepare(socket, ProviderStream).await?;

            Benchmark::serve_calculator(owner, mode).await;
        } else {
            // The TCP caller sends Confirm from the Calculator peer.
            let owner = self.prepare(socket, ClientStream).await?;

            Benchmark::serve_user(owner, mode).await;
        }

        Ok(())
    }
}

struct Benchmark;

impl Benchmark {
    async fn serve_calculator(owner: PreparedTransport<StreamDriver<ProviderStream>>, mode: &str) {
        let options = ChannelOptions::without_health_checks();
        let provider = Provider::<Calculator, _>::new(owner.transport(), options);

        if mode == "notifications" {
            let weak = provider.weak_channel();
            let reply = Progress {
                phase: Phase::Active,
                done_share: None,
                steps: Cow::Borrowed(&[]),
                counts: BTreeMap::new(),
                note: None,
                eta: None,
            };

            provider.subscribe::<IncomingLog>(move |_, _| {
                if let Some(channel) = weak.upgrade()
                    && let Err(Error::Rejection(code)) = channel.send(&reply)
                {
                    channel.close(code);
                }
            });
        } else {
            let send_all = mode == "send-all";

            provider.handle(move |count: Count, responder, _| {
                if send_all {
                    task::spawn_local(async move {
                        let mut items = responder.start(Phase::Active);

                        if items.send_all(1..=count.to).await.is_ok() {
                            items.end((1..=u64::from(count.to)).sum());
                        }
                    });
                } else {
                    task::spawn_local(CalculatorStreams::count_to(
                        count.to,
                        Phase::Active,
                        responder,
                    ));
                }
            });
        }

        let channel = provider.listen().unwrap();
        let _transport = owner.start().unwrap();

        channel.close_event().await;
    }

    async fn serve_user(owner: PreparedTransport<StreamDriver<ClientStream>>, mode: &str) {
        let client =
            Client::<User, _>::new(owner.transport(), ChannelOptions::without_health_checks());

        if mode == "borrowed" {
            client
                .handle_ref::<Confirm>(|request, response, _| {
                    response.respond(request.question.ends_with('?'));
                })
                .unwrap();
        } else {
            let weak = client.weak_channel();

            client.handle(move |request: Confirm<'static>, response, _| {
                if request.question == "pause?" {
                    if let Some(user) = weak.upgrade() {
                        task::spawn_local(Self::send_logs(user, response));
                    }
                } else {
                    response.respond(request.question.ends_with('?'));
                }
            });
        }

        let channel = client.connect().unwrap();
        let _transport = owner.start().unwrap();

        channel.close_event().await;
    }

    async fn send_logs(user: Channel<User, StreamDriver<ClientStream>>, response: Responder<bool>) {
        let log = Log {
            text: "x".repeat(3 << 20).into(),
        };
        let send = async {
            for _ in 0..3 {
                user.drain().await?;
                user.send(&log)?;
            }

            user.drain().await?;
            response.respond(true);

            user.drain().await
        };

        tokio::pin!(send);

        loop {
            tokio::select! {
                result = &mut send => {
                    if let Err(Error::Rejection(code)) = result {
                        user.close(code);
                    }
                    println!("queued {}", user.queued_bytes());
                    break;
                }
                () = tokio::time::sleep(Duration::from_millis(250)) => {
                    println!("queued {}", user.queued_bytes());
                }
            }
        }
    }
}

fn main() {
    let mode: Rc<str> = std::env::args().nth(1).unwrap_or_default().into();
    let encryption = Rc::new(Encryption::from_env());

    LocalRuntime::run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();

        println!("port {}", listener.local_addr().unwrap().port());

        loop {
            let (socket, _) = listener.accept().await.unwrap();
            let mode = Rc::clone(&mode);
            let encryption = Rc::clone(&encryption);

            task::spawn_local(async move {
                encryption.serve(socket, &mode).await.unwrap();
            });
        }
    });
}
