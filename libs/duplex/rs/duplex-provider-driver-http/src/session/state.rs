use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use duplex_tokio::ReadGate;
use tokio::sync::Notify;
use tokio::time::Instant;
use typecast_stream::Record;

use super::Backlog;

pub(super) struct Connection {
    receive: Box<dyn Fn(Record)>,
    disconnect: Box<dyn Fn()>,
    resume: Box<dyn Fn()>,
}

pub(crate) type Scope = Cell<Option<Box<dyn std::any::Any>>>;

pub(crate) struct Session {
    pub(crate) scope: Cell<std::rc::Weak<Scope>>,
    pub(super) ended: Cell<bool>,
    pub(super) backlog: RefCell<Backlog>,
    pub(super) batch_signal: Notify,
    pub(super) last_response_batch: Cell<u64>,
    pub(super) next_poll_release: Cell<Instant>,
    pub(super) post_count: Cell<usize>,
    pub(super) streams: Cell<usize>,
    pub(super) is_active: Cell<bool>,
    pub(super) idle_duration: Cell<Duration>,
    pub(super) connection: RefCell<Option<Rc<Connection>>>,
    pub(crate) read_gate: ReadGate,
}

impl Session {
    pub(crate) fn new(max_backlog: usize) -> Self {
        Self {
            scope: Cell::default(),
            ended: Cell::default(),
            backlog: RefCell::new(Backlog::new(max_backlog)),
            batch_signal: Notify::new(),
            last_response_batch: Cell::new(0),
            next_poll_release: Cell::new(Instant::now()),
            post_count: Cell::new(0),
            streams: Cell::new(0),
            is_active: Cell::new(true),
            idle_duration: Cell::new(Duration::ZERO),
            connection: RefCell::default(),
            read_gate: ReadGate::default(),
        }
    }

    pub(crate) fn connect(
        &self,
        receive: Box<dyn Fn(Record)>,
        disconnect: Box<dyn Fn()>,
        resume: Box<dyn Fn()>,
    ) {
        self.connection.replace(Some(Rc::new(Connection {
            receive,
            disconnect,
            resume,
        })));
    }

    pub(crate) fn receive(&self, batch: Record) {
        let connection = self.connection.borrow().clone();

        if let Some(connection) = connection {
            (connection.receive)(batch);
        }
    }

    pub(crate) fn disconnect(&self) {
        if let Some(connection) = self.connection.take() {
            (connection.disconnect)();
        }
    }

    pub(crate) fn finish(&self) {
        self.ended.set(true);
        self.connection.take();
        self.read_gate.resume();
        self.batch_signal.notify_waiters();
        if let Some(scope) = self.scope.take().upgrade() {
            scope.take();
        }
    }

    pub(crate) fn is_connected(&self) -> bool {
        self.connection.borrow().is_some()
    }

    pub(crate) fn can_start(&self) -> bool {
        !self.ended.get() && !self.is_connected()
    }

    pub(crate) async fn wait_for_disconnect(&self) {
        while self.is_connected() {
            self.batch_signal.notified().await;
        }
    }

    pub(super) fn resume_writes(&self) {
        let connection = self.connection.borrow().clone();

        if let Some(connection) = connection {
            (connection.resume)();
        }
    }
}
