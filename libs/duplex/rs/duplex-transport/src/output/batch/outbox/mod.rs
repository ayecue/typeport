mod buffer;
mod fragment;
mod key;
mod write;

pub(in crate::output::batch) use buffer::{Outbox, RESERVED_HEADER_BYTES};
pub(in crate::output::batch) use key::OutboxKey;
pub(in crate::output) use write::FrameWrite;
pub use write::{FrameTarget, RawBatchWriter};
