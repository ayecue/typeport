use std::cell::{Cell, OnceCell, RefCell};
use std::hash::{BuildHasher, RandomState};

use duplex_core::{Capabilities, ErrorCode};
use duplex_scheduler::{Clock, WebScheduler};
use duplex_transport::{
    CompletionMode, Driver, DriverCapabilities, FailureCategory, StartError, Submission,
    WeakTransport,
};
use typecast_stream::OutboundRecord;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::MessagePort;

use super::control::PortControl;
use super::input::PortListeners;
use super::state::{PortSink, PortState};
use crate::{MessageTarget, WorkerFamily};

/// Carries batches over `postMessage`. The port stays silent until the transport starts.
pub struct PostMessageDriver<R: DriverCapabilities<TransportKind = WorkerFamily>> {
    target: MessageTarget,
    transport: OnceCell<WeakTransport<Self>>,
    listeners: OnceCell<PortListeners>,
    connection_id_rng: RefCell<fastrand::Rng>,
    starting: Cell<bool>,
    state: PortState,
    _attachment: R,
}

impl<R: DriverCapabilities<TransportKind = WorkerFamily>> PostMessageDriver<R> {
    #[must_use]
    pub fn new(target: MessageTarget, attachment: R) -> Self {
        let seed = RandomState::new().hash_one(WebScheduler.now());

        Self {
            target,
            transport: OnceCell::new(),
            listeners: OnceCell::new(),
            connection_id_rng: RefCell::new(fastrand::Rng::with_seed(seed)),
            starting: Cell::new(true),
            state: PortState::default(),
            _attachment: attachment,
        }
    }

    pub(super) fn state(&self) -> &PortState {
        &self.state
    }

    fn install(&self, listeners: &PortListeners) -> Result<(), JsValue> {
        // A replayed message can trigger a close while we acknowledge it.
        listeners.listen_for_close(&self.target)?;
        if self.state.is_disconnected() {
            return Ok(());
        }

        listeners.listen_for_messages(&self.target)?;
        if !self.state.is_disconnected() && self.target.is_instance_of::<MessagePort>() {
            self.target.start_port()?;
        }

        Ok(())
    }
}

impl<R: DriverCapabilities<TransportKind = WorkerFamily>> PortSink for PostMessageDriver<R> {
    fn detach_listeners(&self) {
        // A replaying target may install the listener after invoking it.
        if self.starting.get() {
            return;
        }

        if let Some(listeners) = self.listeners.get() {
            listeners.detach(&self.target);
        }
    }

    fn post_ack(&self) -> bool {
        self.target
            .post_message(&PortControl::Received.encode())
            .is_ok()
    }

    fn post_disconnect(&self, reason: ErrorCode) {
        let _ = self
            .target
            .post_message(&PortControl::Disconnected(reason).encode());
    }

    fn complete_write(&self, sequence: u64) {
        if let Some(transport) = self.transport.get() {
            transport.complete_write(sequence);
        }
    }

    fn fail_write(&self, sequence: u64, failure: FailureCategory) {
        if let Some(transport) = self.transport.get() {
            transport.fail_write(sequence, failure);
        }
    }

    fn disconnect_transport(&self, reason: ErrorCode) {
        if let Some(transport) = self.transport.get() {
            transport.handle_disconnect_with_reason(reason);
        }
    }
}

impl<R: DriverCapabilities<TransportKind = WorkerFamily>> Driver for PostMessageDriver<R> {
    type Scheduler = WebScheduler;

    const CAPABILITIES: Capabilities = R::CAPABILITIES.with(Capabilities::PERSISTENT);
    const COMPLETION: CompletionMode = CompletionMode::Tracked;
    const REPORTS_WRITE_FAILURES: bool = true;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        if self.state.is_disconnected() || self.transport.set(receiver.clone()).is_err() {
            return Err(StartError(ErrorCode::ConnectionLoss));
        }

        let result = self.install(self.listeners.get_or_init(|| PortListeners::new(receiver)));

        self.starting.set(false);
        if self.state.is_disconnected() {
            self.detach_listeners();

            return Ok(());
        }

        result.map_err(|_| StartError(ErrorCode::ConnectionLoss))
    }

    fn transport_name(&self) -> &'static str {
        "worker"
    }

    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission {
        self.state.submit(batch.len(), sequence, self, || {
            let batch = js_sys::Uint8Array::from(batch.as_slice());
            let transfer = js_sys::Array::of1(&batch.buffer());

            self.target
                .post_message_with_transfer(&batch, &transfer)
                .is_ok()
        })
    }

    fn queued_bytes(&self) -> usize {
        self.state.queued_bytes()
    }

    fn is_writable(&self) -> bool {
        // The port must accept replies before the first handshake can start.
        !self.starting.get() && self.state.is_writable()
    }

    fn pause(&self) {
        self.state.pause();
    }

    fn resume(&self) {
        self.state.resume(self);
    }

    fn handle_end(&self) {
        self.state.handle_end(self);
    }

    fn scheduler(&self) -> &WebScheduler {
        &WebScheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        let mut connection_id_rng = self.connection_id_rng.borrow_mut();

        std::array::from_fn(|_| connection_id_rng.u8(..))
    }
}

impl<R: DriverCapabilities<TransportKind = WorkerFamily>> Drop for PostMessageDriver<R> {
    fn drop(&mut self) {
        self.state.disconnect(self, true);
    }
}
