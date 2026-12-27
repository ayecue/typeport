mod aliases;
mod payload;
mod reader;
mod slice;

pub use aliases::{AliasTable, Key};
pub use payload::Frame;
pub use slice::{CORE, Slice, Version};

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
