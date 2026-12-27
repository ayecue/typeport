use typedef_schema::Schema;
use typeport_generator_core::{DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_ts::TsGenerator;

use crate::support::ts::GeneratorFixture;

#[test]
fn should_generate_the_declarations_of_the_fixture() {
    let fixture = GeneratorFixture::create_fixture("declarations", "declarations");
    let schema = Schema::parse(&fixture.read_source()).unwrap();
    let module = SchemaModule::from_schema(
        ModuleName::new("declarations"),
        &schema,
        "tests/typedef/fixtures/declarations.schema",
    );
    let files = TsGenerator
        .generate_schema(&module, &GeneratorFixture::create_options())
        .unwrap();

    fixture.assert_up_to_date(&files[0].text);
}

#[test]
fn should_generate_the_migration_of_the_fixture() {
    GeneratorFixture::generate_migration("migration");
}

#[test]
fn should_generate_the_rule_conversions_of_the_fixture() {
    GeneratorFixture::generate_migration("conversion");
}
