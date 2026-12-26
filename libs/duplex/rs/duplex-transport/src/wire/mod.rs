#[rustfmt::skip]
#[path = "codec.generated.rs"]
mod codec;

pub use codec::*;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
