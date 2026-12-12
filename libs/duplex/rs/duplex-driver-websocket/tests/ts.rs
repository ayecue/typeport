use duplex_test_support::fixtures::resolve_definition_path;
use duplex_test_support::generated::{GeneratedFolder, load_major};
use typeport_generator_core::{DefinitionGenerator, ModuleName, ProtocolModule, Role};
use typeport_generator_ts::{TsGenerator, TsOptions};

#[test]
fn should_generate_the_user_of_the_calculator_for_the_ts_tests() {
    let major = load_major(resolve_definition_path("calculator"), 1);
    let files = GeneratedFolder::create_typescript_package("duplex-driver-websocket", "test");
    let module = ProtocolModule::new(
        ModuleName::new("calculator"),
        major,
        Role::Client,
        format!("calculator {}", major.latest().version),
    );
    let options = TsOptions::default().with_suffix(".generated");

    for file in TsGenerator
        .generate_protocol(&module, &options)
        .expect("the protocol generates")
    {
        files.assert_up_to_date(&file.path, &file.text);
    }
}
