pub mod binary;
mod folder;
pub mod generation;
mod repository;
pub use folder::TempFolder;
pub(crate) use repository::Repository;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
