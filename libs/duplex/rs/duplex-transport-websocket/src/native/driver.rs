use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

use duplex_core::{Capabilities, ErrorCode};
use duplex_scheduler::TokioScheduler;
use duplex_tokio::{RandomBytes, ReadGate};
#[cfg(feature = "security")]
use duplex_transport::Security;
use duplex_transport::{
    CompletionMode, Driver, DriverCapabilities, PreparedTransport, StartError, Submission,
    Transport, TransportOptions, WeakTransport,
};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, watch};
use tokio::task::{self, JoinHandle};
use tokio_tungstenite::tungstenite::Bytes;
use typecast_stream::OutboundRecord;

use super::connection::WebSocketConnection;
use super::task::{BatchReader, BatchSender};
use crate::{MessageLimits, WebSocketFamily};

const ZERO_COPY_MIN: usize = 16 * 1024;

struct TaskPair {
    reader: JoinHandle<()>,
    sender: JoinHandle<()>,
}

/// Sends one binary WebSocket message per Duplex batch.
pub struct WebSocketDriver<R: DriverCapabilities<TransportKind = WebSocketFamily>> {
    roles: PhantomData<R>,
    limits: MessageLimits,
    connection: Cell<Option<WebSocketConnection>>,
    batches: RefCell<Option<mpsc::Sender<(u64, Bytes)>>>,
    tasks: Cell<Option<TaskPair>>,
    pending_bytes: Rc<Cell<usize>>,
    scheduler: TokioScheduler,
    gate: ReadGate,
    end_signal: watch::Sender<bool>,
}

impl<R: DriverCapabilities<TransportKind = WebSocketFamily>> WebSocketDriver<R> {
    /// Start the prepared transport inside a Tokio `LocalSet` or local runtime.
    pub fn prepare(
        _roles: R,
        connection: WebSocketConnection,
        options: TransportOptions,
    ) -> PreparedTransport<Self> {
        Transport::prepare(Self::new(connection), options)
    }

    #[cfg(feature = "security")]
    pub fn prepare_with_security(
        _roles: R,
        connection: WebSocketConnection,
        security: Security,
        options: TransportOptions,
    ) -> PreparedTransport<Self> {
        Transport::prepare_with_security(Self::new(connection), security, options)
    }

    fn new(connection: WebSocketConnection) -> Self {
        Self {
            roles: PhantomData,
            limits: connection.limits,
            connection: Cell::new(Some(connection)),
            batches: RefCell::default(),
            tasks: Cell::default(),
            pending_bytes: Rc::default(),
            scheduler: TokioScheduler::new(),
            gate: ReadGate::default(),
            end_signal: watch::Sender::new(false),
        }
    }

    pub fn limits(&self) -> MessageLimits {
        self.limits
    }

    /// After an orderly end, waits for deliveries preceding a peer Close to finish.
    pub fn await_disconnect(&self) -> impl Future<Output = ()> + 'static + use<R> {
        let mut end_signal = self.end_signal.subscribe();

        async move {
            let _ = end_signal.wait_for(|value| *value).await;
        }
    }

    fn has_ended(&self) -> bool {
        *self.end_signal.borrow()
    }

    fn stop(&self) {
        self.gate.pause();
        if let Some(tasks) = self.tasks.take() {
            tasks.reader.abort();
            // An idle sender performs the closing handshake once its queue disconnects.
            if self.pending_bytes.get() != 0 {
                tasks.sender.abort();
            }
        }

        self.batches.take();
        self.pending_bytes.set(0);
        self.connection.take();
        self.end_signal.send_replace(true);
    }
}

impl<R: DriverCapabilities<TransportKind = WebSocketFamily>> Driver for WebSocketDriver<R> {
    type Scheduler = TokioScheduler;

    const CAPABILITIES: Capabilities = R::CAPABILITIES.with(Capabilities::PERSISTENT);
    const COMPLETION: CompletionMode = CompletionMode::Tracked;
    const REPORTS_WRITE_FAILURES: bool = true;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        let connection = self
            .connection
            .take()
            .ok_or(StartError(ErrorCode::ClosedChannel))?;
        let (batch_sender, batches) = mpsc::channel(1);
        let sender = BatchSender {
            writer: connection.writer,
            batches,
            pending_bytes: Rc::clone(&self.pending_bytes),
            _resource: connection.resource,
        };
        let reader = BatchReader {
            reader: connection.reader,
            max_batch: self.limits.max_batch,
            gate: self.gate.clone(),
        };

        self.batches.replace(Some(batch_sender));
        self.tasks.set(Some(TaskPair {
            sender: task::spawn_local(sender.run(receiver.clone())),
            reader: task::spawn_local(reader.run(receiver)),
        }));

        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "websocket"
    }

    fn is_writable(&self) -> bool {
        self.batches.borrow().is_some() && self.pending_bytes.get() == 0
    }

    fn queued_bytes(&self) -> usize {
        self.pending_bytes.get()
    }

    fn notifies_capacity(&self) -> bool {
        self.pending_bytes.get() != 0
    }

    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission {
        if self.has_ended() {
            return Submission::Failure(ErrorCode::ConnectionLoss);
        }

        let length = batch.len();

        if length > self.limits.max_pending_bytes || self.pending_bytes.get() != 0 {
            return Submission::Failure(ErrorCode::Overload);
        }

        let batches = self.batches.borrow();
        let Some(batch_sender) = batches.as_ref() else {
            return Submission::Failure(ErrorCode::ClosedChannel);
        };
        let bytes = if length < ZERO_COPY_MIN {
            Bytes::copy_from_slice(batch.as_slice())
        } else {
            Bytes::from(batch.into_vec())
        };

        match batch_sender.try_send((sequence, bytes)) {
            Ok(()) => {
                self.pending_bytes.set(length);

                Submission::Pending
            }
            Err(TrySendError::Full(_)) => Submission::Failure(ErrorCode::Overload),
            Err(TrySendError::Closed(_)) => Submission::Failure(ErrorCode::ConnectionLoss),
        }
    }

    fn scheduler(&self) -> &TokioScheduler {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        RandomBytes::generate()
    }

    fn pause(&self) {
        self.gate.pause();
    }

    fn resume(&self) {
        self.gate.resume();
    }

    fn handle_end(&self) {
        self.stop();
    }
}

impl<R: DriverCapabilities<TransportKind = WebSocketFamily>> Drop for WebSocketDriver<R> {
    fn drop(&mut self) {
        self.stop();
    }
}
