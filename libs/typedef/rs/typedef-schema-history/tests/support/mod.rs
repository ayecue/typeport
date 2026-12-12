pub mod golden;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub struct TestFolder {
    pub path: PathBuf,
}

impl TestFolder {
    pub fn new(name: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "typedef-schema-history-{name}-{}-{id}",
            std::process::id()
        ));

        let _ = std::fs::remove_dir_all(&path);

        std::fs::create_dir_all(&path).expect("the test folder");

        Self { path }
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
