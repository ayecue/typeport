use std::path::{Path, PathBuf};

pub struct Fixture;

impl Fixture {
    pub fn find(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join(path)
    }
}
