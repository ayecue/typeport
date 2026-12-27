use duplex_core::Capabilities;
use duplex_scheduler::Scheduler;
use typecast_stream::OutboundRecord;

use super::{CompletionMode, RecordCapacity, StartError, Submission};

pub const DEFAULT_STREAM_WINDOW: u32 = 4096;

pub trait Driver: 'static {
    type Scheduler: Scheduler;
    const CAPABILITIES: Capabilities;
    const STREAM_WINDOW: u32 = DEFAULT_STREAM_WINDOW;
    const RESERVED_HEADER_BYTES: usize = 0;
    const COMPLETION: CompletionMode;
    /// Enables `submission_failures` for tracked drivers that explicitly report failed
    /// writes with [`crate::WeakTransport::fail_write`]. Generic rejections and flush
    /// errors are excluded.
    const REPORTS_WRITE_FAILURES: bool = false;

    /// Install input only after the driver can accept a synchronous reply.
    fn start(&self, receiver: crate::WeakTransport<Self>) -> Result<(), StartError>
    where
        Self: Sized;

    fn transport_name(&self) -> &'static str;

    /// Tracked drivers return `Complete` for synchronous success. After returning `Pending`,
    /// call `WeakTransport::complete_write(sequence)` once or disconnect. The sequence is local
    /// to the transport. Untracked drivers return `Untracked` on handoff. Either mode
    /// can return `Submission::Failure(reason)` to end the transport without attributing a write.
    fn submit(&self, batch: OutboundRecord, sequence: u64) -> Submission;

    /// After returning false, notify the transport with `WeakTransport::resume_writes` when writable.
    fn is_writable(&self) -> bool {
        true
    }

    /// Byte limits for the next `submit`, excluding driver framing. Report these when
    /// outstanding records can temporarily reduce the size of an acceptable record.
    /// Read the counters without invoking callbacks. With `None`, only `submit` checks size.
    fn record_capacity(&self) -> Option<RecordCapacity> {
        None
    }

    /// True while the driver guarantees a `WeakTransport::resume_writes` notification.
    fn notifies_capacity(&self) -> bool {
        !self.is_writable()
    }

    /// Counts toward the transport's pending byte limit.
    fn queued_bytes(&self) -> usize {
        0
    }

    fn scheduler(&self) -> &Self::Scheduler;
    /// Not suitable for cryptographic keys.
    fn random_bytes(&self) -> [u8; 16];
    /// Drivers without pause support may continue reading.
    fn pause(&self) {}
    fn resume(&self) {}

    /// Called once when the transport ends, before endpoints disconnect. After
    /// [`WeakTransport::handle_end_of_stream`](crate::WeakTransport::handle_end_of_stream) with a pending peer Close,
    /// called once the earlier deliveries finish.
    fn handle_end(&self) {}
}

pub type TimerOf<D> = <<D as Driver>::Scheduler as Scheduler>::Timer;
