mod aliases;
mod next;
mod outbox;
mod pass;
mod storage;

pub(in crate::output) use next::NextBatch;
pub(in crate::output) use outbox::FrameWrite;
pub use outbox::{FrameTarget, RawBatchWriter};
pub(in crate::output) use pass::BatchPass;
pub(in crate::output) use storage::{BatchStorage, MAX_BUFFERED_BYTES};

#[cfg(test)]
#[path = "tests/support/shared.rs"]
mod test_support;
