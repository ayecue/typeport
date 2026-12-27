use typedef_schema::Schema;
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_cs::{CsGenerator, CsOptions};

#[test]
fn should_generate_the_declarations_of_the_fixture() {
    let fixture = GeneratedFixture::new(
        "declarations",
        "dotnet/typedef-test-support/src/Generated/Declarations.g.cs",
        "UPDATE_CS",
        "typedef-cs",
    );
    let schema = Schema::parse(&fixture.read_source()).unwrap();
    let module = SchemaModule::from_schema(
        ModuleName::new("declarations"),
        &schema,
        "tests/typedef/fixtures/declarations.schema",
    );
    let options = CsOptions::default().with_namespace("Typeport.Typedef.TestSupport.{Name}");
    let files = CsGenerator.generate_schema(&module, &options).unwrap();

    fixture.assert_up_to_date(&files[0].text);
}
