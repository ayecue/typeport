use tokio::sync::{mpsc, oneshot};

use crate::local::error::{CallError, ThreadEnd};

/// On a Tokio runtime thread, `Iterator::next` returns `None` and `finish_sync` returns `CallError::WouldBlock`.
pub struct CallStream<I, T> {
    item_receiver: mpsc::Receiver<I>,
    outcome: oneshot::Receiver<T>,
}

impl<I, T> CallStream<I, T> {
    pub(in crate::local) fn new(
        item_receiver: mpsc::Receiver<I>,
        outcome: oneshot::Receiver<T>,
    ) -> Self {
        Self {
            item_receiver,
            outcome,
        }
    }

    pub async fn receive(&mut self) -> Option<I> {
        self.item_receiver.recv().await
    }

    pub fn receive_sync(&mut self) -> Result<Option<I>, CallError> {
        CallError::check_thread()?;

        Ok(self.item_receiver.blocking_recv())
    }

    pub async fn finish(mut self) -> Result<T, ThreadEnd> {
        while self.item_receiver.recv().await.is_some() {}

        self.outcome.await.map_err(|_| ThreadEnd)
    }

    pub fn finish_sync(mut self) -> Result<T, CallError> {
        CallError::check_thread()?;
        while self.item_receiver.blocking_recv().is_some() {}

        self.outcome
            .blocking_recv()
            .map_err(|_| CallError::ThreadEnd)
    }
}

impl<I, T> Iterator for CallStream<I, T> {
    type Item = I;

    fn next(&mut self) -> Option<I> {
        self.receive_sync().ok().flatten()
    }
}
