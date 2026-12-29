use duplex_core::ErrorCode;
use duplex_tokio::ReadGate;
use duplex_transport::{Driver, FailureCategory, WeakTransport};
use futures_util::StreamExt;
use typecast_stream::BufferPool;

use super::guard::TaskGuard;
use crate::native::connection::{BoxedReader, ReadFailure};

pub(in crate::native) struct BatchReader {
    pub(in crate::native) reader: BoxedReader,
    pub(in crate::native) max_batch: usize,
    pub(in crate::native) gate: ReadGate,
}

impl BatchReader {
    pub(in crate::native) async fn run<D: Driver>(mut self, transport: WeakTransport<D>) {
        let _guard = TaskGuard(&transport);
        let mut buffers = BufferPool::default();
        let failure = loop {
            self.gate.wait().await;

            let result = self.reader.next().await;

            // A relay can pause input while the read is awaiting a message.
            self.gate.wait().await;

            match result {
                Some(Ok(batch)) if batch.len() <= self.max_batch => {
                    transport.receive(buffers.copy(&batch));
                }
                Some(Ok(_)) => break ReadFailure::Overflow,
                Some(Err(failure)) => break failure,
                None => {
                    transport.handle_end_of_stream();

                    return;
                }
            }
        };

        match failure {
            ReadFailure::Overflow => {
                transport.handle_failure(ErrorCode::Overload, FailureCategory::Framing);
            }
            ReadFailure::Connection => {
                transport.handle_failure(ErrorCode::ConnectionLoss, FailureCategory::Read);
            }
        }
    }
}
