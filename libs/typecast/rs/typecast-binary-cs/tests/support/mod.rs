use std::path::Path;

use typedef_test_support::GeneratedFixture;

pub struct BinaryFixture;

impl BinaryFixture {
    pub fn create(name: &str, file: &str) -> GeneratedFixture {
        GeneratedFixture::with_path(
            name,
            Path::new(env!("TYPECAST")).join(format!(
                "dotnet/typecast-binary/tests/Generated/{file}.g.cs"
            )),
            "UPDATE_CS",
            "typecast-binary-cs",
        )
    }
}
