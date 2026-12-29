use std::cell::Cell;

use duplex_local_messaging::{PortReceiver, PortSender};
use duplex_tokio::ReadGate;
use duplex_transport::{DriverCapabilities, WeakTransport};
use tokio::task::{self, JoinHandle};
use typecast_stream::OutboundRecord;

use super::driver::PortDriver;
use crate::WorkerFamily;

#[derive(Default)]
pub(super) struct PortTasks {
    read: Cell<Option<JoinHandle<()>>>,
    write: Cell<Option<JoinHandle<()>>>,
}

impl PortTasks {
    pub(super) fn start_reads<R: DriverCapabilities<TransportKind = WorkerFamily>>(
        &self,
        mut input: PortReceiver,
        gate: ReadGate,
        transport: WeakTransport<PortDriver<R>>,
    ) {
        self.read.set(Some(task::spawn_local(async move {
            loop {
                gate.wait().await;

                let Some(batch) = input.take_pending().await else {
                    break;
                };

                // Reads can pause while the port waits for this batch.
                gate.wait().await;
                transport.receive(batch.bytes().to_vec());
                gate.wait().await;
                if transport
                    .upgrade()
                    .is_none_or(|owner| owner.end_reason().is_some())
                {
                    return;
                }

                batch.acknowledge();
            }

            transport.handle_end_of_stream();
        })));
    }

    pub(super) fn start_write<R: DriverCapabilities<TransportKind = WorkerFamily>>(
        &self,
        mut sender: PortSender,
        batch: OutboundRecord,
        sequence: u64,
        transport: WeakTransport<PortDriver<R>>,
    ) {
        self.write.set(Some(task::spawn_local(async move {
            if sender.send(batch.as_slice()).await.is_err() || sender.flush().await.is_err() {
                // The reader receives the close reason after any preceding data.
                return;
            }

            if let Some(owner) = transport.upgrade()
                && owner.end_reason().is_none()
            {
                owner.driver().finish_write(sender);
                transport.complete_write(sequence);
            }
        })));
    }

    pub(super) fn stop_reads(&self) {
        if let Some(task) = self.read.take() {
            task.abort();
        }
    }
}

impl Drop for PortTasks {
    fn drop(&mut self) {
        self.stop_reads();
        if let Some(task) = self.write.take() {
            task.abort();
        }
    }
}
