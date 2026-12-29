use std::cell::{Cell, OnceCell};
use std::marker::PhantomData;
use std::rc::Rc;

use duplex_scheduler::TokioScheduler;
use duplex_tokio::ReadGate;
use duplex_transport::{DriverCapabilities, PreparedTransport};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;

use super::{StreamDriver, StreamFamily};
use crate::StreamOptions;
#[cfg(feature = "stdio")]
use crate::stdio::Stdio;

pub(super) struct StreamIo {
    pub(super) reader: Box<dyn AsyncRead + Unpin>,
    pub(super) writer: Box<dyn AsyncWrite + Unpin>,
}

impl<R: DriverCapabilities<TransportKind = StreamFamily>> StreamDriver<R> {
    pub fn prepare(
        roles: R,
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
        options: impl Into<StreamOptions>,
    ) -> PreparedTransport<Self> {
        Self::prepare_with_name(roles, "stream", reader, writer, options)
    }

    pub fn prepare_with_name(
        roles: R,
        name: &'static str,
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
        options: impl Into<StreamOptions>,
    ) -> PreparedTransport<Self> {
        let parts = StreamIo {
            reader: Box::new(reader),
            writer: Box::new(writer),
        };

        options.into().prepare(Self::new(roles, name, parts))
    }

    #[cfg(feature = "tcp")]
    pub fn prepare_tcp(
        roles: R,
        stream: tokio::net::TcpStream,
        options: impl Into<StreamOptions>,
    ) -> std::io::Result<PreparedTransport<Self>> {
        stream.set_nodelay(true)?;

        let (reader, writer) = stream.into_split();

        Ok(Self::prepare_with_name(
            roles, "tcp", reader, writer, options,
        ))
    }

    #[cfg(feature = "stdio")]
    pub fn prepare_stdio(roles: R, options: impl Into<StreamOptions>) -> PreparedTransport<Self> {
        Self::prepare_standard_streams(roles, Stdio::open(), options.into())
    }

    /// Redirect process stdout to stderr and reserve the original stdout for protocol records.
    #[cfg(feature = "stdio")]
    pub fn prepare_reserved_stdio(
        roles: R,
        options: impl Into<StreamOptions>,
    ) -> std::io::Result<PreparedTransport<Self>> {
        Ok(Self::prepare_standard_streams(
            roles,
            Stdio::reserve()?,
            options.into(),
        ))
    }

    #[cfg(feature = "stdio")]
    fn prepare_standard_streams(
        roles: R,
        stdio: Stdio,
        options: StreamOptions,
    ) -> PreparedTransport<Self> {
        let parts = StreamIo {
            reader: stdio.reader,
            writer: stdio.writer,
        };
        let driver = Self::new(roles, "stdio", parts);

        #[cfg(unix)]
        driver.saved_flags.set(stdio.saved_flags);

        options.prepare(driver)
    }

    fn new(_roles: R, name: &'static str, parts: StreamIo) -> Self {
        Self {
            roles: PhantomData,
            name,
            parts: Cell::new(Some(parts)),
            tasks: Cell::default(),
            batches: OnceCell::new(),
            queued_bytes: Rc::default(),
            gate: ReadGate::default(),
            scheduler: TokioScheduler::new(),
            ended: watch::Sender::new(false),
            #[cfg(all(unix, feature = "stdio"))]
            saved_flags: Cell::default(),
        }
    }
}
