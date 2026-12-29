use std::path::Path;

pub struct Fixture;

impl Fixture {
    pub fn find(path: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
            .display()
            .to_string()
    }
}
