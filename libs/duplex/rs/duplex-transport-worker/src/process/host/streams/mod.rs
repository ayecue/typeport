mod line_buffer;
mod reader;
mod stderr;
mod stdin;

pub(crate) use reader::StderrReader;
pub use stderr::{StderrLineCallback, StderrMode};
pub(super) use stdin::Stdin;
