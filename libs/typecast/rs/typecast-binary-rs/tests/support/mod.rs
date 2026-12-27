pub mod nested;

use std::path::Path;

use typedef_test_support::GeneratedFixture;

pub struct BinaryFixture;

impl BinaryFixture {
    pub fn create(name: &str) -> GeneratedFixture {
        Self::in_folder("", name)
    }

    fn in_folder(folder: &str, name: &str) -> GeneratedFixture {
        GeneratedFixture::with_path(
            name,
            Path::new(env!("TYPECAST"))
                .join("rs/typecast-test-support/src/binary")
                .join(folder)
                .join(format!("{name}.generated.rs")),
            "UPDATE_RS",
            "typecast-binary-rs",
        )
    }
}
