use std::cell::{Cell, RefCell};
use std::hash::{BuildHasher, RandomState};
use std::marker::PhantomData;

use duplex_core::{Capabilities, ErrorCode};
use duplex_scheduler::{Clock, WebScheduler};
#[cfg(feature = "security")]
use duplex_transport::Security;
use duplex_transport::{
    CompletionMode, Driver, DriverCapabilities, PreparedTransport, RecordCapacity, StartError,
    Submission, Transport, TransportOptions, WeakTransport,
};
use typecast_stream::OutboundRecord;
use web_sys::WebSocket;

use super::connection::{BrowserConnection, BrowserSource};
use super::socket::ActiveSocket;
use crate::{MessageLimits, WebSocketFamily};

/// Sends one binary message per batch. Browsers report no write completion, so relays and
/// draining are unavailable.
pub struct WebSocketDriver<R: DriverCapabilities<TransportKind = WebSocketFamily>> {
    roles: PhantomData<R>,
    limits: MessageLimits,
    source: Cell<Option<BrowserSource>>,
    active_socket: RefCell<Option<ActiveSocket>>,
    connection_id_rng: RefCell<fastrand::Rng>,
}

impl<R: DriverCapabilities<TransportKind = WebSocketFamily>> WebSocketDriver<R> {
    pub fn prepare(
        _roles: R,
        connection: BrowserConnection,
        options: TransportOptions,
    ) -> PreparedTransport<Self> {
        Transport::prepare(Self::new(connection), options)
    }

    #[cfg(feature = "security")]
    pub fn prepare_with_security(
        _roles: R,
        connection: BrowserConnection,
        security: Security,
        options: TransportOptions,
    ) -> PreparedTransport<Self> {
        Transport::prepare_with_security(Self::new(connection), security, options)
    }

    fn new(connection: BrowserConnection) -> Self {
        let seed = RandomState::new().hash_one(WebScheduler.now());

        Self {
            roles: PhantomData,
            limits: connection.limits,
            source: Cell::new(Some(connection.source)),
            active_socket: RefCell::default(),
            connection_id_rng: RefCell::new(fastrand::Rng::with_seed(seed)),
        }
    }

    pub fn limits(&self) -> MessageLimits {
        self.limits
    }

    fn has_state(&self, state: u16) -> bool {
        self.active_socket
            .borrow()
            .as_ref()
            .is_some_and(|active| active.socket().ready_state() == state)
    }

    fn stop(&self) {
        let active_socket = self.active_socket.take();

        drop(active_socket);
        if let Some(BrowserSource::Socket(socket)) = self.source.take() {
            ActiveSocket::close_socket(&socket);
        }
    }
}

impl<R: DriverCapabilities<TransportKind = WebSocketFamily>> Driver for WebSocketDriver<R> {
    type Scheduler = WebScheduler;

    const CAPABILITIES: Capabilities = R::CAPABILITIES.with(Capabilities::PERSISTENT);
    const COMPLETION: CompletionMode = CompletionMode::Untracked;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), StartError> {
        let socket = match self.source.take() {
            Some(BrowserSource::Url(url)) => {
                WebSocket::new(&url).map_err(|_| StartError(ErrorCode::ConnectionLoss))?
            }
            Some(BrowserSource::Socket(socket)) => socket,
            None => return Err(StartError(ErrorCode::ClosedChannel)),
        };

        if !ActiveSocket::is_usable(&socket) {
            return Err(StartError(ErrorCode::ConnectionLoss));
        }

        self.active_socket
            .borrow_mut()
            .insert(ActiveSocket::new(socket, receiver, self.limits.max_batch))
            .install_handlers();

        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "websocket"
    }

    fn is_writable(&self) -> bool {
        self.has_state(WebSocket::OPEN)
    }

    fn notifies_capacity(&self) -> bool {
        self.has_state(WebSocket::CONNECTING)
    }

    fn record_capacity(&self) -> Option<RecordCapacity> {
        let limit = self.limits.max_pending_bytes;

        Some(RecordCapacity {
            available: limit.saturating_sub(self.queued_bytes()),
            limit,
        })
    }

    fn queued_bytes(&self) -> usize {
        self.active_socket
            .borrow()
            .as_ref()
            .map_or(0, |active| active.socket().buffered_amount() as usize)
    }

    fn submit(&self, batch: OutboundRecord, _sequence: u64) -> Submission {
        if !self.is_writable() {
            return Submission::Failure(ErrorCode::ConnectionLoss);
        }

        if self.queued_bytes().saturating_add(batch.len()) > self.limits.max_pending_bytes {
            return Submission::Failure(ErrorCode::Overload);
        }

        let was_sent = self
            .active_socket
            .borrow()
            .as_ref()
            .is_some_and(|active| active.socket().send_with_u8_array(batch.as_slice()).is_ok());

        if was_sent {
            Submission::Untracked
        } else {
            Submission::Failure(ErrorCode::ConnectionLoss)
        }
    }

    fn scheduler(&self) -> &WebScheduler {
        &WebScheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        let mut connection_id_rng = self.connection_id_rng.borrow_mut();

        std::array::from_fn(|_| connection_id_rng.u8(..))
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
