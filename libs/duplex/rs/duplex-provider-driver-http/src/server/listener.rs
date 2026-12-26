use std::cell::RefCell;
use std::io;
use std::net::SocketAddr;
use std::rc::Rc;

use duplex_provider_tokio::Acceptor;
use duplex_transport::{PreparedTransport, Transport};
use duplex_transport_http::DownstreamMode;
use hyper::StatusCode;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, ToSocketAddrs};
use tokio::task::{self, JoinHandle, JoinSet};

use super::cors::Cors;
use super::{HttpOptions, Server};
use crate::driver::HttpDriver;

pub struct HttpServer<M: DownstreamMode> {
    address: SocketAddr,
    server: Rc<Server<M>>,
    tasks: [JoinHandle<()>; 2],
}

impl<M: DownstreamMode> HttpServer<M> {
    pub async fn bind<H: 'static, E>(
        address: impl ToSocketAddrs,
        options: HttpOptions,
        configure: impl Fn(&Transport<HttpDriver<M>>) -> Result<H, E> + 'static,
    ) -> io::Result<Self> {
        Self::bind_with_options(
            address,
            options,
            duplex_transport::TransportOptions::default(),
            configure,
        )
        .await
    }

    pub async fn bind_with_options<H: 'static, E>(
        address: impl ToSocketAddrs,
        options: HttpOptions,
        transport_options: duplex_transport::TransportOptions,
        configure: impl Fn(&Transport<HttpDriver<M>>) -> Result<H, E> + 'static,
    ) -> io::Result<Self> {
        Self::listen(
            address,
            options,
            move |driver| Transport::prepare(driver, transport_options.clone()),
            configure,
        )
        .await
    }

    #[cfg(feature = "security")]
    pub async fn bind_with_security<H: 'static, E>(
        address: impl ToSocketAddrs,
        options: HttpOptions,
        transport_options: duplex_transport::TransportOptions,
        security: impl Fn() -> duplex_transport::Security + 'static,
        configure: impl Fn(&Transport<HttpDriver<M>>) -> Result<H, E> + 'static,
    ) -> io::Result<Self> {
        Self::listen(
            address,
            options,
            move |driver| {
                Transport::prepare_with_security(driver, security(), transport_options.clone())
            },
            configure,
        )
        .await
    }

    async fn listen<H: 'static, E>(
        address: impl ToSocketAddrs,
        options: HttpOptions,
        prepare: impl Fn(HttpDriver<M>) -> PreparedTransport<HttpDriver<M>> + 'static,
        configure: impl Fn(&Transport<HttpDriver<M>>) -> Result<H, E> + 'static,
    ) -> io::Result<Self> {
        options.validate()?;

        let listener = TcpListener::bind(address).await?;
        let address = listener.local_addr()?;
        let server = Rc::new(Server {
            cors: Cors::new(options.allow_origin.as_deref(), options.preflight_max_age),
            options,
            prepare: Box::new(prepare),
            buffers: RefCell::default(),
            clients: RefCell::default(),
            configure: Box::new(move |transport| {
                let handles = configure(transport).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

                Ok(Box::new(handles))
            }),
            closed: std::cell::Cell::new(false),
        });
        let listen_task = task::spawn_local(Server::listen(Rc::clone(&server), listener));
        let sweep_task = task::spawn_local(Server::sweep(Rc::clone(&server)));

        Ok(Self {
            address,
            server,
            tasks: [listen_task, sweep_task],
        })
    }

    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.address
    }
}

impl<M: DownstreamMode> Drop for HttpServer<M> {
    fn drop(&mut self) {
        self.server.closed.set(true);
        for task in &self.tasks {
            task.abort();
        }

        for entry in self.server.clients.take().into_values() {
            entry.client.disconnect();
        }
    }
}

impl<M: DownstreamMode> Server<M> {
    async fn listen(self: Rc<Self>, listener: TcpListener) {
        let acceptor = Acceptor::new(listener);
        let mut connections = JoinSet::new();

        loop {
            let (stream, _) = tokio::select! {
                result = acceptor.accept() => result,
                _ = connections.join_next(), if !connections.is_empty() => continue,
            };
            let _ = stream.set_nodelay(true);
            let server = Rc::clone(&self);

            connections.spawn_local(async move {
                let service = service_fn(move |request| Rc::clone(&server).handle(request));
                let _ = http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            });
        }
    }
}
