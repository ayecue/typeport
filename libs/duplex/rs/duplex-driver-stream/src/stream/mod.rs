mod disconnect;
#[cfg(feature = "stdio")]
mod stdio;

use std::cell::Cell;
use std::future::Future;
use std::rc::Rc;

use disconnect::Disconnect;
use duplex_core::{Capabilities, Driver, Transport, WeakTransport};
use duplex_scheduler::TokioScheduler;
use duplex_tokio::ReadGate;
#[cfg(all(unix, feature = "stdio"))]
use stdio::SavedFlags;
#[cfg(feature = "stdio")]
use stdio::Stdio;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::{self, JoinHandle};
use typecast_binary::LengthEnvelope;
use typecast_stream::{OutboundRecord, RecordStream};

pub struct StreamDriver {
    name: &'static str,
    batches: UnboundedSender<OutboundRecord>,
    queued_bytes: Rc<Cell<usize>>,
    read_task: JoinHandle<()>,
    write_task: JoinHandle<()>,
    scheduler: TokioScheduler,
    gate: ReadGate,
    disconnect: Disconnect,
    #[cfg(all(unix, feature = "stdio"))]
    saved_flags: Option<SavedFlags>,
}

impl StreamDriver {
    #[must_use]
    pub fn create_transport(
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
    ) -> Transport<Self> {
        Self::create_named_transport("stream", reader, writer)
    }

    #[must_use]
    pub fn create_named_transport(
        name: &'static str,
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
    ) -> Transport<Self> {
        Transport::new(|transport| Self::new(name, reader, writer, transport))
    }

    #[cfg(feature = "stdio")]
    #[must_use]
    pub fn from_stdio() -> Transport<Self> {
        Self::from_stdio_parts(Stdio::open())
    }

    /// Redirects standard output to standard error (`print!`, and on Unix writes to file descriptor 1) and uses a
    /// duplicate of the original standard output for transport `"stdio"`.
    #[cfg(feature = "stdio")]
    pub fn from_reserved_stdio() -> std::io::Result<Transport<Self>> {
        Ok(Self::from_stdio_parts(Stdio::reserve()?))
    }

    #[cfg(feature = "stdio")]
    fn from_stdio_parts(stdio: Stdio) -> Transport<Self> {
        Transport::new(|transport| {
            #[cfg(unix)]
            {
                let mut driver = Self::new("stdio", stdio.reader, stdio.writer, transport);

                driver.saved_flags = stdio.saved_flags;

                driver
            }

            #[cfg(not(unix))]
            Self::new("stdio", stdio.reader, stdio.writer, transport)
        })
    }

    pub fn from_tcp(stream: TcpStream) -> std::io::Result<Transport<Self>> {
        stream.set_nodelay(true)?;

        let (reader, writer) = stream.into_split();

        Ok(Self::create_named_transport("tcp", reader, writer))
    }

    #[cfg(feature = "security")]
    #[must_use]
    pub fn create_secure_transport(
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
        security: duplex_core::Security,
    ) -> Transport<Self> {
        Transport::with_security(
            |transport| Self::new("stream", reader, writer, transport),
            security,
        )
    }

    fn new(
        name: &'static str,
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
        transport: WeakTransport<Self>,
    ) -> Self {
        let (batches, batch_rx) = mpsc::unbounded_channel();
        let queued_bytes = Rc::new(Cell::new(0));
        let gate = ReadGate::default();
        let disconnect = Disconnect::default();

        Self {
            name,
            batches,
            queued_bytes: Rc::clone(&queued_bytes),
            read_task: task::spawn_local(Self::read(
                reader,
                gate.clone(),
                disconnect.clone(),
                transport.clone(),
            )),
            write_task: task::spawn_local(Self::write(
                writer,
                batch_rx,
                queued_bytes,
                disconnect.clone(),
                transport,
            )),
            scheduler: TokioScheduler::new(),
            gate,
            disconnect,
            #[cfg(all(unix, feature = "stdio"))]
            saved_flags: None,
        }
    }

    /// Completes on EOF, a read failure, or a write failure. The transport's channels then end with `ConnectionLoss`.
    pub fn disconnect_event(&self) -> impl Future<Output = ()> + 'static {
        self.disconnect.clone().wait()
    }

    async fn read(
        mut reader: impl AsyncRead + Unpin,
        gate: ReadGate,
        disconnect: Disconnect,
        transport: WeakTransport<Self>,
    ) {
        let mut stream = RecordStream::<LengthEnvelope>::default();

        loop {
            gate.wait().await;

            let data = match reader.read(stream.prepare_read_target()).await {
                Ok(0) | Err(_) => break,
                Ok(data) => data,
            };

            if stream.read(data, |batch| transport.receive(batch)).is_err() {
                break;
            }
        }

        disconnect.set();
        transport.handle_disconnect();
    }

    async fn write(
        mut writer: impl AsyncWrite + Unpin,
        mut batches: UnboundedReceiver<OutboundRecord>,
        queued_bytes: Rc<Cell<usize>>,
        disconnect: Disconnect,
        transport: WeakTransport<Self>,
    ) {
        while let Some(batch) = batches.recv().await {
            if Self::write_queue(&mut writer, batch, &mut batches, &queued_bytes)
                .await
                .is_err()
            {
                queued_bytes.set(0);
                disconnect.set();
                transport.handle_disconnect();

                return;
            }
        }
    }

    async fn write_queue(
        writer: &mut (impl AsyncWrite + Unpin),
        mut batch: OutboundRecord,
        batches: &mut UnboundedReceiver<OutboundRecord>,
        queued_bytes: &Cell<usize>,
    ) -> std::io::Result<()> {
        loop {
            writer.write_all(batch.as_slice()).await?;
            queued_bytes.set(queued_bytes.get().saturating_sub(batch.len()));

            match batches.try_recv() {
                Ok(next) => batch = next,
                Err(_) => return writer.flush().await,
            }
        }
    }
}

impl Driver for StreamDriver {
    type Scheduler = TokioScheduler;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;
    const RESERVED_HEADER_BYTES: usize = RecordStream::<LengthEnvelope>::RESERVED_HEADER_BYTES;

    fn transport_name(&self) -> &'static str {
        self.name
    }

    fn send(&self, mut batch: OutboundRecord) {
        RecordStream::<LengthEnvelope>::enclose(&mut batch);

        let length = batch.len();

        if self.batches.send(batch).is_ok() {
            self.queued_bytes.set(self.queued_bytes.get() + length);
        }
    }

    fn queued_bytes(&self) -> usize {
        self.queued_bytes.get()
    }

    fn scheduler(&self) -> &TokioScheduler {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        duplex_tokio::RandomBytes::generate()
    }

    fn pause(&self) {
        self.gate.pause();
    }

    fn resume(&self) {
        self.gate.resume();
    }
}

impl Drop for StreamDriver {
    fn drop(&mut self) {
        self.read_task.abort();
        self.write_task.abort();
    }
}
