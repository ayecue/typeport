use std::path::{Path, PathBuf};

pub struct Fixture;

impl Fixture {
    pub fn find(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }

    pub fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).expect("the folder is created");

        for entry in std::fs::read_dir(from).expect("the folder") {
            let entry = entry.expect("the directory entry is readable");
            let target = to.join(entry.file_name());

            if entry.path().is_dir() {
                Self::copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).expect("the file is copied");
            }
        }
    }
}
