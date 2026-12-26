use tokio::sync::mpsc;

use crate::local::error::Cancellation;

pub struct CallWriter<I>(mpsc::Sender<I>);

impl<I> CallWriter<I> {
    pub(in crate::local) fn new(item_sender: mpsc::Sender<I>) -> Self {
        Self(item_sender)
    }

    pub async fn send(&self, item: I) -> Result<(), Cancellation> {
        self.0.send(item).await.map_err(|_| Cancellation)
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.is_closed()
    }

    pub(in crate::local) async fn await_cancel(&self) {
        self.0.closed().await;
    }
}

impl<I> Clone for CallWriter<I> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
