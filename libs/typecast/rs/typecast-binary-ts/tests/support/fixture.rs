use std::path::Path;

use typedef_test_support::GeneratedFixture;
use typeport_generator_ts::TsOptions;

pub struct BinaryFixture;

impl BinaryFixture {
    pub fn create_options() -> TsOptions {
        TsOptions::default()
            .with_package("@typeport/typecast-binary", "../src/index.js")
            .with_suffix(".generated")
    }

    pub fn create(name: &str) -> GeneratedFixture {
        GeneratedFixture::with_path(
            name,
            Path::new(env!("TYPECAST"))
                .join(format!("ts/typecast-binary/test/{name}.generated.ts")),
            "UPDATE_TS",
            "typecast-binary-ts",
        )
    }
}
