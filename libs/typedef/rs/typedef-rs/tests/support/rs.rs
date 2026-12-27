use typedef_schema::TypeMigration;
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{
    DefinitionGenerator, ModuleName, SchemaMigrationModule, SchemaModule,
};
use typeport_generator_rs::{RsGenerator, RsOptions};

pub struct GeneratorFixture;

impl GeneratorFixture {
    pub fn create_fixture(name: &str) -> GeneratedFixture {
        GeneratedFixture::new(
            name,
            &format!("rs/typedef-test-support/src/fixtures/{name}.generated.rs"),
            "UPDATE_RS",
            "typedef-rs",
        )
    }

    pub fn generate_migration(folder: &str) {
        let [older, newer] = [1, 2].map(|major| GeneratedFixture::read_major(folder, major));
        let rules = GeneratedFixture::read_migration(folder, 2);
        let migration = TypeMigration::new(&older, &newer, &rules).unwrap();
        let files = RsGenerator
            .generate_schema_migration(
                &SchemaMigrationModule {
                    older: SchemaModule::from_schema(
                        ModuleName::new(folder).with_major(1),
                        &older,
                        "",
                    ),
                    newer: SchemaModule::from_schema(ModuleName::new(folder), &newer, ""),
                    migration: &migration,
                    source: format!("majors 1 and 2 of tests/typedef/fixtures/{folder}"),
                },
                &RsOptions::default(),
            )
            .unwrap();

        Self::create_fixture(folder).assert_up_to_date(&files[0].text);
    }
}
