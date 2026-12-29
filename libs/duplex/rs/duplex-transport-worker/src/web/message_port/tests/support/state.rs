use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_local_messaging::Port;
use duplex_relay::Relay;
use duplex_scheduler::{Clock, LocalTask, Scheduler, Sleep};
use duplex_transport::frame::CORE_MAJOR;
use duplex_transport::{
    CompletionMode, Driver, Error, FailureCategory, Submission, Transport, WeakTransport,
};
use typecast_stream::OutboundRecord;

use super::super::{PortSink, PortState};

type SequenceCallback = Box<dyn FnOnce(u64)>;
type DisconnectCallback = Box<dyn FnOnce(ErrorCode)>;
type DeferredTask = Box<dyn FnOnce()>;
type ReceiveCallback = Box<dyn FnMut(&Transport<TestPortDriver>, &[u8])>;

#[derive(Default)]
pub(super) struct StubSink {
    end_reason: Cell<Option<ErrorCode>>,
    acks: Cell<usize>,
    disconnects: RefCell<Vec<ErrorCode>>,
    detach_count: Cell<usize>,
    completed: RefCell<Vec<u64>>,
    failed_writes: RefCell<Vec<(u64, FailureCategory)>>,
    fail_ack: Cell<bool>,
    on_complete: RefCell<Option<SequenceCallback>>,
    on_disconnect: RefCell<Option<DisconnectCallback>>,
}

impl StubSink {
    pub(super) fn fail_acks(&self) {
        self.fail_ack.set(true);
    }

    pub(super) fn set_on_complete(&self, callback: impl FnOnce(u64) + 'static) {
        self.on_complete.replace(Some(Box::new(callback)));
    }

    pub(super) fn set_on_disconnect(&self, callback: impl FnOnce(ErrorCode) + 'static) {
        self.on_disconnect.replace(Some(Box::new(callback)));
    }

    pub(super) fn ack_count(&self) -> usize {
        self.acks.get()
    }

    pub(super) fn detach_count(&self) -> usize {
        self.detach_count.get()
    }

    pub(super) fn disconnects(&self) -> Vec<ErrorCode> {
        self.disconnects.borrow().clone()
    }

    pub(super) fn completed(&self) -> Vec<u64> {
        self.completed.borrow().clone()
    }

    pub(super) fn failed_writes(&self) -> Vec<(u64, FailureCategory)> {
        self.failed_writes.borrow().clone()
    }

    pub(super) fn end_reason(&self) -> Option<ErrorCode> {
        self.end_reason.get()
    }
}

impl PortSink for StubSink {
    fn detach_listeners(&self) {
        self.detach_count.set(self.detach_count.get() + 1);
    }

    fn post_ack(&self) -> bool {
        if self.fail_ack.get() {
            return false;
        }

        self.acks.set(self.acks.get() + 1);

        true
    }

    fn post_disconnect(&self, reason: ErrorCode) {
        self.disconnects.borrow_mut().push(reason);
    }

    fn complete_write(&self, sequence: u64) {
        self.completed.borrow_mut().push(sequence);
        if let Some(callback) = self.on_complete.borrow_mut().take() {
            callback(sequence);
        }
    }

    fn fail_write(&self, sequence: u64, failure: FailureCategory) {
        self.failed_writes.borrow_mut().push((sequence, failure));
        if self.end_reason.get().is_none() {
            self.end_reason.set(Some(ErrorCode::ConnectionLoss));
        }
    }

    fn disconnect_transport(&self, reason: ErrorCode) {
        if self.end_reason.get().is_none() {
            self.end_reason.set(Some(reason));
        }

        if let Some(callback) = self.on_disconnect.borrow_mut().take() {
            callback(reason);
        }
    }
}

#[derive(Default)]
pub(super) struct NoopTimer;

#[derive(Clone, Default)]
pub(super) struct TestScheduler {
    tasks: Rc<RefCell<VecDeque<DeferredTask>>>,
}

impl TestScheduler {
    pub(super) fn run_deferred(&self) {
        while let Some(task) = self.tasks.borrow_mut().pop_front() {
            task();
        }
    }
}

impl Clock for TestScheduler {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn sleep(&self, delay: Duration) -> Sleep {
        Sleep::from_scheduler(self, delay)
    }
}

impl Scheduler for TestScheduler {
    type Timer = NoopTimer;

    fn defer(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back(task);
    }

    fn schedule_timeout(&self, _delay: Duration, _task: Box<dyn FnOnce()>) -> NoopTimer {
        NoopTimer
    }

    fn schedule_interval(&self, _interval: Duration, _task: Box<dyn Fn()>) -> NoopTimer {
        NoopTimer
    }

    fn spawn(&self, _task: LocalTask) {}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WireEvent {
    Batch(Vec<u8>),
    Ack,
    Disconnect(ErrorCode),
}

#[derive(Default)]
pub(super) struct PortLog {
    sent: RefCell<Vec<WireEvent>>,
    queue: RefCell<VecDeque<WireEvent>>,
    fail_ack: Cell<bool>,
    listeners_attached: Cell<bool>,
    detach_count: Cell<usize>,
}

impl PortLog {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            listeners_attached: Cell::new(true),
            ..Self::default()
        })
    }

    pub(super) fn sent(&self) -> Vec<WireEvent> {
        self.sent.borrow().clone()
    }

    pub(super) fn ack_count(&self) -> usize {
        self.sent
            .borrow()
            .iter()
            .filter(|event| matches!(event, WireEvent::Ack))
            .count()
    }

    pub(super) fn disconnects(&self) -> Vec<ErrorCode> {
        self.sent
            .borrow()
            .iter()
            .filter_map(|event| match event {
                WireEvent::Disconnect(reason) => Some(*reason),
                _ => None,
            })
            .collect()
    }

    pub(super) fn listeners_attached(&self) -> bool {
        self.listeners_attached.get()
    }

    pub(super) fn detach_count(&self) -> usize {
        self.detach_count.get()
    }

    fn push_outgoing(&self, peer: &Self, event: WireEvent) {
        self.sent.borrow_mut().push(event.clone());
        peer.queue.borrow_mut().push_back(event);
    }
}

pub(super) struct TestPortDriver {
    transport: std::cell::OnceCell<WeakTransport<Self>>,
    scheduler: TestScheduler,
    state: PortState,
    own: Rc<PortLog>,
    peer: Rc<PortLog>,
    fail_submit: Cell<bool>,
    on_receive: RefCell<Option<ReceiveCallback>>,
}

impl TestPortDriver {
    fn new(scheduler: TestScheduler, own: Rc<PortLog>, peer: Rc<PortLog>) -> Self {
        Self {
            scheduler,
            own,
            peer,
            transport: std::cell::OnceCell::new(),
            state: PortState::default(),
            fail_submit: Cell::new(false),
            on_receive: RefCell::new(None),
        }
    }

    fn receiver(&self) -> &WeakTransport<Self> {
        self.transport.get().unwrap()
    }

    pub(super) fn state(&self) -> &PortState {
        &self.state
    }

    pub(super) fn log(&self) -> &PortLog {
        &self.own
    }

    pub(super) fn log_handle(&self) -> Rc<PortLog> {
        Rc::clone(&self.own)
    }

    pub(super) fn fail_submits(&self) {
        self.fail_submit.set(true);
    }

    pub(super) fn fail_acks(&self) {
        self.own.fail_ack.set(true);
    }

    pub(super) fn set_on_receive(&self, callback: impl FnMut(&Transport<Self>, &[u8]) + 'static) {
        self.on_receive.replace(Some(Box::new(callback)));
    }

    pub(super) fn deliver_next(&self) -> bool {
        let Some(event) = self.own.queue.borrow_mut().pop_front() else {
            return false;
        };

        if !self.own.listeners_attached.get() {
            return true;
        }

        let Some(active_transport) = self.receiver().upgrade() else {
            return true;
        };

        match event {
            WireEvent::Ack => self.state.handle_batch_receival(self),
            WireEvent::Disconnect(reason) => self.state.handle_peer_disconnect(self, reason),
            WireEvent::Batch(bytes) => self.state.handle_batch(self, || {
                let callback = self.on_receive.borrow_mut().take();

                if let Some(mut callback) = callback {
                    callback(&active_transport, &bytes);
                    if self.on_receive.borrow().is_none() {
                        self.on_receive.replace(Some(callback));
                    }
                } else {
                    self.receiver().receive(bytes);
                }
            }),
        }

        true
    }

    pub(super) fn deliver_close(&self) {
        if !self.own.listeners_attached.get() {
            return;
        }

        if self.receiver().upgrade().is_some() {
            self.state.handle_close(self);
        }
    }
}

impl PortSink for TestPortDriver {
    fn detach_listeners(&self) {
        self.own.listeners_attached.set(false);
        self.own.detach_count.set(self.own.detach_count.get() + 1);
    }

    fn post_ack(&self) -> bool {
        if self.own.fail_ack.get() {
            return false;
        }

        self.own.push_outgoing(&self.peer, WireEvent::Ack);

        true
    }

    fn post_disconnect(&self, reason: ErrorCode) {
        self.own
            .push_outgoing(&self.peer, WireEvent::Disconnect(reason));
    }

    fn complete_write(&self, sequence: u64) {
        self.receiver().complete_write(sequence);
    }

    fn fail_write(&self, sequence: u64, failure: FailureCategory) {
        self.receiver().fail_write(sequence, failure);
    }

    fn disconnect_transport(&self, reason: ErrorCode) {
        self.receiver().handle_disconnect_with_reason(reason);
    }
}

impl Driver for TestPortDriver {
    type Scheduler = TestScheduler;

    const CAPABILITIES: Capabilities = Capabilities::DUPLEX;
    const COMPLETION: CompletionMode = CompletionMode::Tracked;
    const REPORTS_WRITE_FAILURES: bool = true;

    fn start(&self, receiver: WeakTransport<Self>) -> Result<(), duplex_transport::StartError> {
        assert!(self.transport.set(receiver).is_ok());

        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "worker"
    }

    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission {
        self.state.submit(batch.len(), sequence, self, || {
            if self.fail_submit.get() {
                return false;
            }

            self.own
                .push_outgoing(&self.peer, WireEvent::Batch(batch.as_slice().to_vec()));

            true
        })
    }

    fn queued_bytes(&self) -> usize {
        self.state.queued_bytes()
    }

    fn is_writable(&self) -> bool {
        self.state.is_writable()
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

    fn scheduler(&self) -> &TestScheduler {
        &self.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0x5a; 16]
    }
}

impl Drop for TestPortDriver {
    fn drop(&mut self) {
        self.state.disconnect(self, true);
    }
}

pub(super) struct PortPair {
    pub(super) local: Transport<TestPortDriver>,
    pub(super) peer: Transport<TestPortDriver>,
    pub(super) scheduler: TestScheduler,
}

impl PortPair {
    pub(super) fn create() -> Self {
        let scheduler = TestScheduler::default();
        let local_log = PortLog::new();
        let peer_log = PortLog::new();
        let local = TestPortDriver::new(
            scheduler.clone(),
            Rc::clone(&local_log),
            Rc::clone(&peer_log),
        );
        let peer = TestPortDriver::new(scheduler.clone(), peer_log, local_log);

        Self {
            local: Transport::prepare(local, duplex_transport::TransportOptions::default())
                .start()
                .unwrap(),
            peer: Transport::prepare(peer, duplex_transport::TransportOptions::default())
                .start()
                .unwrap(),
            scheduler,
        }
    }

    #[cfg(feature = "security")]
    pub(super) fn prepare_secure(
        local_security: duplex_transport::Security,
        peer_security: duplex_transport::Security,
    ) -> (Self, duplex_transport::PreparedTransport<TestPortDriver>) {
        let scheduler = TestScheduler::default();
        let local_log = PortLog::new();
        let peer_log = PortLog::new();
        let local = TestPortDriver::new(
            scheduler.clone(),
            Rc::clone(&local_log),
            Rc::clone(&peer_log),
        );
        let peer = TestPortDriver::new(scheduler.clone(), peer_log, local_log);
        let owner = Transport::prepare_with_security(
            local,
            local_security,
            duplex_transport::TransportOptions::default(),
        );
        let pair = Self {
            local: owner.transport().clone(),
            peer: Transport::prepare_with_security(
                peer,
                peer_security,
                duplex_transport::TransportOptions::default(),
            )
            .start()
            .unwrap(),
            scheduler,
        };

        (pair, owner)
    }

    pub(super) fn pump(&self) {
        loop {
            self.scheduler.run_deferred();

            let delivered = self.local.driver().deliver_next() | self.peer.driver().deliver_next();

            if !delivered {
                break;
            }
        }
    }

    pub(super) fn spawn_relay(
        transport: &Transport<TestPortDriver>,
        channel: u32,
        role: Role,
    ) -> (Relay<TestPortDriver>, Port) {
        let mut port = None;
        let relay =
            Relay::try_spawn_channel(transport, channel, role, |created| port = Some(created))
                .expect("relay should attach");

        (relay, port.expect("relay callback should provide port"))
    }

    pub(super) fn poll_now<T>(future: impl Future<Output = T>) -> Poll<T> {
        let mut future = pin!(future);
        let mut context = Context::from_waker(Waker::noop());

        future.as_mut().poll(&mut context)
    }

    pub(super) fn poll_relay(relay: &mut Relay<TestPortDriver>) -> Poll<()> {
        let mut context = Context::from_waker(Waker::noop());

        std::pin::Pin::new(relay).poll(&mut context)
    }

    pub(super) fn poll_drain(transport: &Transport<TestPortDriver>) -> Poll<Result<(), Error>> {
        Self::poll_now(transport.drain())
    }

    pub(super) fn encode_ping_batch(channel: u32, connection: u32, alias: Option<u32>) -> Vec<u8> {
        let key = alias.map_or(0u8, |alias| u8::try_from(alias * 2 - 1).unwrap());
        let mut bytes = vec![CORE_MAJOR, 1, key, Role::Client as u8];

        bytes.extend_from_slice(&channel.to_le_bytes());
        bytes.extend_from_slice(&connection.to_le_bytes());
        bytes.push(0x88);

        bytes
    }

    pub(super) fn encode_alias_ping_batch(alias: u32) -> Vec<u8> {
        vec![CORE_MAJOR, 1, u8::try_from(alias * 2).unwrap(), 0x88]
    }
}
