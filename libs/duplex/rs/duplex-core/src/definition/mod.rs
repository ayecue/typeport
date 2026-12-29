mod error;
mod frame;
mod role;
#[rustfmt::skip]
#[path = "../definition.generated.rs"]
mod schema;
mod version;

pub use schema::*;
pub use version::CORE;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
