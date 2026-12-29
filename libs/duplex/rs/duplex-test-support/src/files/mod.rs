pub mod binary;
pub mod generation;
mod repository;
pub(crate) use repository::Repository;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
