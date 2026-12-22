use typedef_schema::{Schema, TypeMigration};
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{
    DefinitionGenerator, ModuleName, SchemaMigrationModule, SchemaModule,
};
use typeport_generator_rs::{RsGenerator, RsOptions};

fn create_fixture(name: &str) -> GeneratedFixture {
    GeneratedFixture::new(
        name,
        &format!("rs/typedef-core/tests/support/{name}.generated.rs"),
        "UPDATE_RS",
        "typedef-rs",
    )
}

#[test]
fn should_generate_the_declarations_of_the_fixture() {
    let fixture = create_fixture("declarations");
    let schema = Schema::parse(&fixture.read_source()).unwrap();
    let module = SchemaModule::from_schema(
        ModuleName::new("declarations"),
        &schema,
        "libs/typedef/fixtures/declarations.schema",
    );
    let files = RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .unwrap();

    fixture.assert_up_to_date(&files[0].text);
}

#[test]
fn should_satisfy_clippy_for_bounds_near_constants_and_long_numbers() {
    let schema = Schema::parse(
        "struct View {\n    pitch: f32(-1.5708..=1.5708),\n    zoom: f64(0.5..=100000.25),\n    \
         range: u64(0..=10000000),\n}\n",
    )
    .unwrap();
    let module = SchemaModule::from_schema(ModuleName::new("camera"), &schema, "camera");
    let text = &RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .unwrap()[0]
        .text;

    assert!(
        text.contains(
            "#[allow(\n                clippy::approx_constant,\n                reason = \"the schema states this \
             number, not the constant it is close to\"\n            )]\n            const VALIDATION"
        ),
        "{text}"
    );
    assert!(text.contains("max: 100_000.25"), "{text}");
    assert!(text.contains("max: 10_000_000"), "{text}");
    assert!(!text.contains("100000"), "{text}");
}

#[test]
fn should_generate_the_migration_of_the_fixture() {
    generate_migration("migration");
}

#[test]
fn should_generate_the_rule_conversions_of_the_fixture() {
    generate_migration("conversion");
}

fn generate_migration(folder: &str) {
    let [older, newer] = [1, 2].map(|major| GeneratedFixture::read_major(folder, major));
    let rules = GeneratedFixture::read_migration(folder, 2);
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();
    let files = RsGenerator
        .generate_schema_migration(
            &SchemaMigrationModule {
                older: SchemaModule::from_schema(ModuleName::new(folder).with_major(1), &older, ""),
                newer: SchemaModule::from_schema(ModuleName::new(folder), &newer, ""),
                migration: &migration,
                source: format!("majors 1 and 2 of libs/typedef/fixtures/{folder}"),
            },
            &RsOptions::default(),
        )
        .unwrap();

    create_fixture(folder).assert_up_to_date(&files[0].text);
}
