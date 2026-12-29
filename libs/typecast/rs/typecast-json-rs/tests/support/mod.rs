use std::path::Path;

use typecast_json_rs::JsonCodec;
use typedef_rs::{RuntimeImportTable, RustCodec, RustTypeMapper, RustValidation};
use typedef_schema::{AdditionTable, RequirementTable, Schema};
use typedef_test_support::{GeneratedFixture, RustSource};

pub struct Support;

impl Support {
    pub fn create_fixture(name: &str) -> GeneratedFixture {
        GeneratedFixture::with_path(
            name,
            Path::new(env!("TYPECAST")).join(format!(
                "rs/typecast-test-support/src/json/{name}.generated.rs"
            )),
            "UPDATE_RS",
            "typecast-json-rs",
        )
    }

    pub fn with_codec<T>(
        schema: &Schema,
        additions: &AdditionTable,
        run: impl FnOnce(&JsonCodec<'_>) -> T,
    ) -> T {
        let runtime = RuntimeImportTable::new();
        let requirements = RequirementTable::new(schema);
        let rust = RustTypeMapper::new(schema, None, &runtime);
        let validation = RustValidation::new(schema, &requirements, &runtime);
        let codec = JsonCodec::new(&rust, &validation, additions);

        run(&codec)
    }

    pub fn render(schema: &Schema, additions: &AdditionTable, name: &str) -> String {
        Self::with_codec(schema, additions, |codec| {
            let declaration = schema.find_declaration(name).expect("declaration exists");

            RustSource::compact(&codec.generate_type_items(declaration))
        })
    }
}
