#[rustfmt::skip]
#[path = "codec.generated.rs"]
mod generated;

pub use generated::*;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
