use std::cell::Cell;
use std::rc::Rc;

use tokio::sync::Notify;

#[derive(Clone, Default)]
pub(crate) struct Disconnect {
    is_set: Rc<Cell<bool>>,
    signal: Rc<Notify>,
}

impl Disconnect {
    pub(crate) fn set(&self) {
        self.is_set.set(true);
        self.signal.notify_waiters();
    }

    pub(crate) async fn wait(self) {
        while !self.is_set.get() {
            self.signal.notified().await;
        }
    }
}
