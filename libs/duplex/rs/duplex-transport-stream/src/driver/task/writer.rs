use std::cell::Cell;
use std::rc::Rc;

use duplex_transport::{DriverCapabilities, FailureCategory, WeakTransport};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc::Receiver;
use typecast_stream::OutboundRecord;

use super::guard::Task;
use crate::{StreamDriver, StreamFamily};

impl<R: DriverCapabilities<TransportKind = StreamFamily>> StreamDriver<R> {
    pub(in crate::driver) async fn write(
        mut writer: impl AsyncWrite + Unpin,
        mut batches: Receiver<(u64, OutboundRecord)>,
        queued_bytes: Rc<Cell<usize>>,
        transport: WeakTransport<Self>,
    ) {
        let _task = Task(&transport);

        while let Some((sequence, batch)) = batches.recv().await {
            let failure = if writer.write_all(batch.as_slice()).await.is_err() {
                Some(FailureCategory::Write)
            } else if writer.flush().await.is_err() {
                Some(FailureCategory::Flush)
            } else {
                None
            };

            drop(batch);
            queued_bytes.set(0);
            if let Some(category) = failure {
                transport.fail_write(sequence, category);

                return;
            }

            transport.complete_write(sequence);
        }
    }
}
