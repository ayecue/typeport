use std::io;
use std::net::SocketAddr;

use duplex_channel::ChannelOptions;
use duplex_client_driver_http::{
    ByteStream as ClientByteStream, EventStream as ClientEventStream, HttpDriver,
    HttpOptions as ClientHttpOptions, LongPoll as ClientLongPoll,
};
use duplex_provider_driver_http::{
    ByteStream as ServerByteStream, DownstreamMode, EventStream as ServerEventStream,
    HttpOptions as ServerHttpOptions, HttpServer, LongPoll as ServerLongPoll,
};
use duplex_transport::{PreparedTransport, Transport, TransportOptions};

use crate::drivers::calculator::attach_all_providers;
use crate::drivers::security::TestSecurity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMode {
    LongPoll,
    Events,
    Stream,
}

pub struct HttpTestProvider;

impl HttpTestProvider {
    pub async fn bind<M: DownstreamMode>(
        secure: bool,
        signed_batches: bool,
        allow_origin: Option<String>,
    ) -> io::Result<HttpServer<M>> {
        let options = ServerHttpOptions {
            allow_origin,
            ..ServerHttpOptions::default()
        };

        if secure {
            HttpServer::<M>::bind_with_security(
                "127.0.0.1:0",
                options,
                TransportOptions::default(),
                move || TestSecurity::provider_noise(signed_batches),
                move |transport| {
                    let bundle = attach_all_providers(
                        transport,
                        ChannelOptions {
                            stream_window: Some(8),
                            ..ChannelOptions::default()
                        },
                        true,
                    );

                    Ok::<_, ()>(bundle)
                },
            )
            .await
        } else {
            HttpServer::<M>::bind("127.0.0.1:0", options, |transport| {
                let bundle = attach_all_providers(
                    transport,
                    ChannelOptions {
                        stream_window: Some(8),
                        ..ChannelOptions::default()
                    },
                    false,
                );

                Ok::<_, ()>(bundle)
            })
            .await
        }
    }

    pub async fn serve_mode(
        mode: HttpMode,
        secure: bool,
        signed_batches: bool,
        allow_origin: Option<String>,
        on_ready: impl FnOnce(SocketAddr),
    ) -> io::Result<()> {
        match mode {
            HttpMode::LongPoll => {
                let server =
                    Self::bind::<ServerLongPoll>(secure, signed_batches, allow_origin).await?;

                on_ready(server.local_addr());
                std::future::pending::<()>().await;

                Ok(())
            }
            HttpMode::Events => {
                let server =
                    Self::bind::<ServerEventStream>(secure, signed_batches, allow_origin).await?;

                on_ready(server.local_addr());
                std::future::pending::<()>().await;

                Ok(())
            }
            HttpMode::Stream => {
                let server =
                    Self::bind::<ServerByteStream>(secure, signed_batches, allow_origin).await?;

                on_ready(server.local_addr());
                std::future::pending::<()>().await;

                Ok(())
            }
        }
    }
}

pub struct HttpTestClient;

impl HttpTestClient {
    pub fn prepare_long_poll(
        url: String,
        secure: bool,
        signed_batches: bool,
        untrusted: bool,
    ) -> PreparedTransport<HttpDriver<ClientLongPoll>> {
        Self::prepare::<ClientLongPoll>(url, secure, signed_batches, untrusted)
    }

    pub fn prepare_events(
        url: String,
        secure: bool,
        signed_batches: bool,
        untrusted: bool,
    ) -> PreparedTransport<HttpDriver<ClientEventStream>> {
        Self::prepare::<ClientEventStream>(url, secure, signed_batches, untrusted)
    }

    pub fn prepare_stream(
        url: String,
        secure: bool,
        signed_batches: bool,
        untrusted: bool,
    ) -> PreparedTransport<HttpDriver<ClientByteStream>> {
        Self::prepare::<ClientByteStream>(url, secure, signed_batches, untrusted)
    }

    fn prepare<M: duplex_client_driver_http::DownstreamMode>(
        url: String,
        secure: bool,
        signed_batches: bool,
        untrusted: bool,
    ) -> PreparedTransport<HttpDriver<M>> {
        let driver = HttpDriver::<M>::new(ClientHttpOptions::new(url)).expect("valid HTTP options");

        if secure {
            let security = if untrusted {
                TestSecurity::untrusted_client_noise(signed_batches)
            } else {
                TestSecurity::client_noise(signed_batches)
            };

            Transport::prepare_with_security(driver, security, TransportOptions::default())
        } else {
            Transport::prepare(driver, TransportOptions::default())
        }
    }
}
