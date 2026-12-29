mod aliases;
mod next;
mod outbox;
mod pass;
mod policy;
mod slice;
mod slicer;
mod storage;

pub(in crate::output) use next::NextBatch;
pub(in crate::output) use outbox::FrameWrite;
pub use outbox::{FrameTarget, RawBatchWriter};
pub(in crate::output) use pass::OrderedPass;
pub use policy::OrderedStrategyFactory;
pub(in crate::output) use storage::{MAX_BUFFERED_BYTES, OrderedStorage};

#[cfg(test)]
#[path = "tests/support/shared.rs"]
mod test_support;
