mod codec;
mod hex;

#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "declarations.generated.rs"]
pub mod declarations;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fill.generated.rs"]
pub mod fill;
pub mod nested;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "strings.generated.rs"]
pub mod strings;

pub use codec::BinaryCodec;
pub use hex::Hex;
