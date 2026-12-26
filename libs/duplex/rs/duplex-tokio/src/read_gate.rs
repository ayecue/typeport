use std::cell::Cell;
use std::rc::Rc;

use tokio::sync::Notify;

#[derive(Clone, Default)]
pub struct ReadGate(Rc<Gate>);

#[derive(Default)]
struct Gate {
    is_closed: Cell<bool>,
    open_signal: Notify,
}

impl ReadGate {
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.0.is_closed.get()
    }

    pub fn pause(&self) {
        self.0.is_closed.set(true);
    }

    pub fn resume(&self) {
        self.0.is_closed.set(false);
        self.0.open_signal.notify_waiters();
    }

    pub async fn wait(&self) {
        while self.0.is_closed.get() {
            self.0.open_signal.notified().await;
        }
    }
}
