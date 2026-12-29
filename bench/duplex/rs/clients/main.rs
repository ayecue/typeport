//! Loopback server for the Node multi-client benchmark.
//! Use `ENCRYPTION=noise-signed` with `notifications` for the `tcp-user PORT secure` example.
#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::{Channel, ChannelOptions, Responder};
use duplex_client::Client;
use duplex_client_driver_stream::ClientStream;
use duplex_provider::Provider;
use duplex_provider_driver_stream::{ProviderStream, StreamDriver, StreamOptions};
use duplex_test_support::drivers::{TestSecurity, TestTls};
use duplex_test_support::fixtures::CalculatorStreamFixture;
use duplex_test_support::fixtures::calculator_client::{Confirm, Log, User};
use duplex_test_support::fixtures::calculator_provider::{
    Calculator, Count, Log as IncomingLog, Phase, Progress,
};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{DriverCapabilities, Error, PreparedTransport};
use duplex_transport_stream::StreamFamily;
use tokio::net::{TcpListener, TcpStream};
use tokio::task;
use tokio_rustls::TlsAcceptor;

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
            Ok("tls") => {
                let folder = std::env::var("TLS_CREDENTIALS").unwrap();

                Self::Tls(TestTls::server_acceptor(Path::new(&folder)).unwrap())
            }
            _ => Self::Off,
        }
    }

    async fn prepare<R: DriverCapabilities<TransportKind = StreamFamily>>(
        &self,
        socket: TcpStream,
        role: R,
    ) -> std::io::Result<PreparedTransport<StreamDriver<R>>> {
        let options = StreamOptions::default();

        match self {
            Self::Off => StreamDriver::prepare_tcp(role, socket, options),
            Self::Noise { sign_batches } => StreamDriver::prepare_tcp(
                role,
                socket,
                options.with_security(TestSecurity::provider_noise(*sign_batches)),
            ),
            Self::Tls(acceptor) => {
                socket.set_nodelay(true)?;

                let (reader, writer) = tokio::io::split(acceptor.accept(socket).await?);

                Ok(StreamDriver::prepare_with_name(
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
            let progress = Progress {
                phase: Phase::Active,
                done_share: None,
                steps: Cow::Borrowed(&[]),
                counts: BTreeMap::new(),
                note: None,
                eta: None,
            };

            provider.subscribe::<IncomingLog>(move |_, _| {
                if let Some(channel) = weak.upgrade()
                    && let Err(Error::Rejection(code)) = channel.send(&progress)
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
                    task::spawn_local(CalculatorStreamFixture::count_to(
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
