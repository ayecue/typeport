use duplex_tokio::Cancellation;
use tokio::sync::mpsc;

/// Sends stream items from the handler thread.
pub struct ResponseWriter<I> {
    items: mpsc::Sender<I>,
}

impl<I> ResponseWriter<I> {
    pub(in crate::handler) fn new(items: mpsc::Sender<I>) -> Self {
        Self { items }
    }

    /// Blocks until stream credit is available. Returns `Cancellation` when the caller cancels or the channel closes.
    ///
    /// # Panics
    ///
    /// On a thread that runs a Tokio runtime; a `HandlerThread` has no Tokio runtime.
    pub fn send(&self, item: I) -> Result<(), Cancellation> {
        self.items.blocking_send(item).map_err(|_| Cancellation)
    }

    pub fn has_cancellation(&self) -> bool {
        self.items.is_closed()
    }
}

impl<I> Clone for ResponseWriter<I> {
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
        }
    }
}
