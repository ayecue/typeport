use std::io;
use std::net::SocketAddr;
use std::path::Path;

use duplex_channel::ChannelOptions;
use duplex_client_driver_stream::{ClientStream, StreamDriver as ClientStreamDriver};
use duplex_core::{Protocol, Role};
use duplex_local_messaging::Port;
use duplex_provider_driver_stream::{ProviderStream, StreamDriver as ProviderStreamDriver};
use duplex_relay::Relay;
use duplex_transport::{PreparedTransport, Transport};
use duplex_transport_stream::StreamOptions;
use tokio::net::{TcpListener, TcpStream};
use tokio::task;
use tokio_rustls::TlsAcceptor;

use super::calculator::{attach_all_providers, attach_calculator_v2_provider};
use super::security::TestSecurity;
use super::tls::TestTls;
use crate::fixtures::calculator_provider::Calculation;
use crate::fixtures::login_provider::Login;
use crate::fixtures::tracking_provider::Tracking;
use crate::fixtures::vault_provider::Vault;

pub struct TcpTestProvider {
    listener: TcpListener,
    secure: bool,
    signed_batches: bool,
    tls: Option<TlsAcceptor>,
    v2_migration: Option<bool>,
}

impl TcpTestProvider {
    pub async fn bind(secure: bool, signed_batches: bool) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;

        Ok(Self {
            listener,
            secure,
            signed_batches,
            tls: None,
            v2_migration: None,
        })
    }

    pub async fn bind_tls(tls_dir: &Path) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let acceptor = TestTls::server_acceptor(tls_dir)?;

        Ok(Self {
            listener,
            secure: false,
            signed_batches: true,
            tls: Some(acceptor),
            v2_migration: None,
        })
    }

    pub async fn bind_v2(with_migration: bool) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;

        Ok(Self {
            listener,
            secure: false,
            signed_batches: true,
            tls: None,
            v2_migration: Some(with_migration),
        })
    }

    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.listener.local_addr().expect("bound TCP address")
    }

    pub async fn serve_one(&self) -> io::Result<()> {
        let (socket, _) = self.listener.accept().await?;
        let mut options = StreamOptions::default();

        if self.secure {
            options = options.with_security(TestSecurity::provider_noise(self.signed_batches));
        }

        let owner = if let Some(acceptor) = &self.tls {
            socket.set_nodelay(true)?;

            let (reader, writer) = tokio::io::split(acceptor.accept(socket).await?);

            ProviderStreamDriver::prepare_with_name(ProviderStream, "tcp", reader, writer, options)
        } else {
            ProviderStream::prepare_tcp(socket, options)?
        };
        let channel_options = ChannelOptions {
            stream_window: Some(8),
            ..ChannelOptions::default()
        };

        if let Some(with_migration) = self.v2_migration {
            let channel =
                attach_calculator_v2_provider(owner.transport(), channel_options, with_migration);
            let transport: Transport<ProviderStreamDriver<ProviderStream>> =
                owner.start().expect("TCP v2 provider transport starts");

            tokio::select! {
                _ = channel.close_event() => {}
                () = transport.driver().await_disconnect() => {}
            }
        } else {
            let bundle = attach_all_providers(owner.transport(), channel_options, self.secure);
            let transport: Transport<ProviderStreamDriver<ProviderStream>> =
                owner.start().expect("TCP provider transport starts");

            tokio::select! {
                _ = bundle.calculator.close_event() => {}
                () = transport.driver().await_disconnect() => {}
            }
        }

        Ok(())
    }
}

pub struct TcpTestClient;

impl TcpTestClient {
    pub async fn prepare(
        port: u16,
        secure: bool,
        signed_batches: bool,
        untrusted: bool,
    ) -> io::Result<PreparedTransport<ClientStreamDriver<ClientStream>>> {
        let mut options = StreamOptions::default();

        if secure {
            options = options.with_security(if untrusted {
                TestSecurity::untrusted_client_noise(signed_batches)
            } else {
                TestSecurity::client_noise(signed_batches)
            });
        }

        ClientStream::connect(("127.0.0.1", port), options).await
    }

    pub async fn prepare_tls(
        port: u16,
        tls_dir: &Path,
    ) -> io::Result<PreparedTransport<ClientStreamDriver<ClientStream>>> {
        let connector = TestTls::client_connector(tls_dir)?;
        let socket = TcpStream::connect(("127.0.0.1", port)).await?;

        socket.set_nodelay(true)?;

        let tls = connector.connect(TestTls::server_name(), socket).await?;
        let (reader, writer) = tokio::io::split(tls);

        Ok(ClientStreamDriver::prepare_with_name(
            ClientStream,
            "tcp",
            reader,
            writer,
            StreamOptions::default(),
        ))
    }
}

pub struct TcpTestRelay {
    listener: TcpListener,
    upstream_port: u16,
    secure: bool,
    signed_batches: bool,
}

impl TcpTestRelay {
    pub async fn bind(upstream_port: u16, secure: bool, signed_batches: bool) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;

        Ok(Self {
            listener,
            upstream_port,
            secure,
            signed_batches,
        })
    }

    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.listener.local_addr().expect("bound relay address")
    }

    pub async fn serve_one(&self) -> io::Result<()> {
        let (downstream_socket, _) = self.listener.accept().await?;
        let mut downstream_opts = StreamOptions::default();

        if self.secure {
            downstream_opts =
                downstream_opts.with_security(TestSecurity::provider_noise(self.signed_batches));
        }

        let downstream_owner = ProviderStream::prepare_tcp(downstream_socket, downstream_opts)?;
        let upstream_owner =
            TcpTestClient::prepare(self.upstream_port, self.secure, self.signed_batches, false)
                .await?;

        let mut channel_ids = vec![
            Calculation::CHANNEL_ID,
            Login::CHANNEL_ID,
            Tracking::CHANNEL_ID,
        ];

        if self.secure {
            channel_ids.push(Vault::CHANNEL_ID);
        }

        let mut tasks = Vec::new();

        for channel_id in channel_ids {
            let mut down_port: Option<Port> = None;
            let down_relay = Relay::spawn_channel(
                downstream_owner.transport(),
                channel_id,
                Role::Provider,
                |port| down_port = Some(port),
            );
            let mut up_port: Option<Port> = None;
            let up_relay = Relay::spawn_channel(
                upstream_owner.transport(),
                channel_id,
                Role::Client,
                |port| up_port = Some(port),
            );

            let (mut down_tx, mut down_rx) = down_port.expect("downstream port").split();
            let (mut up_tx, mut up_rx) = up_port.expect("upstream port").split();

            tasks.push(task::spawn_local(down_relay));
            tasks.push(task::spawn_local(up_relay));
            tasks.push(task::spawn_local(async move {
                while let Some(batch) = down_rx.take_pending().await {
                    if up_tx.send(batch.bytes()).await.is_err() {
                        break;
                    }

                    batch.acknowledge();
                }
            }));
            tasks.push(task::spawn_local(async move {
                while let Some(batch) = up_rx.take_pending().await {
                    if down_tx.send(batch.bytes()).await.is_err() {
                        break;
                    }

                    batch.acknowledge();
                }
            }));
        }

        let downstream = downstream_owner
            .start()
            .expect("relay downstream transport starts");
        let upstream = upstream_owner
            .start()
            .expect("relay upstream transport starts");

        tokio::select! {
            () = downstream.driver().await_disconnect() => {}
            () = upstream.driver().await_disconnect() => {}
        }

        drop(downstream);
        drop(upstream);
        for handle in tasks {
            handle.abort();
        }

        Ok(())
    }
}
