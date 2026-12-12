use typedef_schema::{Schema, TypeMigration};
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{
    DefinitionGenerator, ModuleName, SchemaMigrationModule, SchemaModule,
};
use typeport_generator_ts::{TsGenerator, TsOptions};

fn create_options() -> TsOptions {
    TsOptions::default().with_package("@typeport/typedef-core", "../src/index.js")
}

fn create_fixture(folder: &str, file: &str) -> GeneratedFixture {
    GeneratedFixture::new(
        folder,
        &format!("ts/typedef-core/test/{file}.generated.ts"),
        "UPDATE_TS",
        "typedef-ts",
    )
}

#[test]
fn should_generate_the_declarations_of_the_fixture() {
    let fixture = create_fixture("declarations", "declarations");
    let schema = Schema::parse(&fixture.read_source()).unwrap();
    let module = SchemaModule::from_schema(
        ModuleName::new("declarations"),
        &schema,
        "libs/typedef/fixtures/declarations.schema",
    );
    let files = TsGenerator
        .generate_schema(&module, &create_options())
        .unwrap();

    fixture.assert_up_to_date(&files[0].text);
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
    let [older_schema, newer_schema] =
        [1, 2].map(|major| GeneratedFixture::read_major(folder, major));
    let rules = GeneratedFixture::read_migration(folder, 2);
    let migration = TypeMigration::new(&older_schema, &newer_schema, &rules).unwrap();
    let options = TsOptions {
        file: "{name}.newer".to_owned(),
        older_file: "{name}.older".to_owned(),
        ..create_options().with_suffix(".generated")
    };
    let [older, newer] = [(1, &older_schema), (2, &newer_schema)].map(|(major, schema)| {
        let module = ModuleName::new(folder);

        SchemaModule::from_schema(
            if major == 1 {
                module.with_major(1)
            } else {
                module
            },
            schema,
            format!("major {major} of libs/typedef/fixtures/{folder}"),
        )
    });
    let newer_files = TsGenerator.generate_schema(&newer, &options).unwrap();
    let migration_files = TsGenerator
        .generate_schema_migration(
            &SchemaMigrationModule {
                older,
                newer,
                migration: &migration,
                source: format!("majors 1 and 2 of libs/typedef/fixtures/{folder}"),
            },
            &options,
        )
        .unwrap();

    create_fixture(folder, &format!("{folder}.newer")).assert_up_to_date(&newer_files[0].text);
    create_fixture(folder, &format!("{folder}.older")).assert_up_to_date(&migration_files[0].text);
    create_fixture(folder, folder).assert_up_to_date(&migration_files[1].text);
}
