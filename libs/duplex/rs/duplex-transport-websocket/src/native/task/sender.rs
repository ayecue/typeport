use std::any::Any;
use std::cell::Cell;
use std::future::poll_fn;
use std::rc::Rc;
use std::time::Duration;

use duplex_core::ErrorCode;
use duplex_transport::{Driver, FailureCategory, WeakTransport};
use futures_util::SinkExt;
use tokio::sync::mpsc::Receiver;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Bytes;

use super::guard::TaskGuard;
use crate::native::connection::BoxedWriter;
use crate::native::socket::SendFailure;

/// Limits how long a peer that stopped reading can delay the end of the connection.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

pub(in crate::native) struct BatchSender {
    pub(in crate::native) writer: BoxedWriter,
    pub(in crate::native) batches: Receiver<(u64, Bytes)>,
    pub(in crate::native) pending_bytes: Rc<Cell<usize>>,
    pub(in crate::native) _resource: Option<Box<dyn Any>>,
}

impl BatchSender {
    pub(in crate::native) async fn run<D: Driver>(mut self, transport: WeakTransport<D>) {
        let _guard = TaskGuard(&transport);

        while let Some((sequence, batch)) = self.batches.recv().await {
            let result = self.send(batch).await;

            self.pending_bytes.set(0);
            if let Err(failure) = result {
                match failure {
                    SendFailure::Disconnect => transport.handle_disconnect(),
                    SendFailure::Overload => {
                        transport.handle_disconnect_with_reason(ErrorCode::Overload);
                    }
                    SendFailure::Write => transport.fail_write(sequence, FailureCategory::Write),
                    SendFailure::Flush => transport.fail_write(sequence, FailureCategory::Flush),
                }

                return;
            }

            transport.complete_write(sequence);
        }

        // Without a WebSocket Close, the peer reports a read failure instead of an orderly end.
        let _ = timeout(CLOSE_TIMEOUT, self.writer.close()).await;
    }

    async fn send(&mut self, batch: Bytes) -> Result<(), SendFailure> {
        poll_fn(|context| self.writer.poll_ready_unpin(context))
            .await
            .map_err(|failure| failure.unwrap_or(SendFailure::Disconnect))?;
        self.writer
            .start_send_unpin(batch)
            .map_err(|failure| failure.unwrap_or(SendFailure::Write))?;

        self.writer
            .flush()
            .await
            .map_err(|failure| failure.unwrap_or(SendFailure::Flush))
    }
}
