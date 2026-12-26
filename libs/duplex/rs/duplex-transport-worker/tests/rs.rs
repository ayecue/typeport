use duplex_test_support::generation::{DefinitionFixture, OutputFolder};
use typeport_generator_core::{DefinitionGenerator, ModuleName, ProtocolModule, Role};
use typeport_generator_rs::{RsGenerator, RsOptions};

#[test]
fn should_generate_the_work_modules_for_the_test_worker() {
    let major = DefinitionFixture::load_major("work", 1);
    let folder =
        OutputFolder::create_rust("duplex-transport-worker", "tests/support/process/protocol");

    for role in [Role::Provider, Role::Client] {
        let module = ProtocolModule::new(
            ModuleName::new("work"),
            major,
            role,
            format!("work {}", major.latest().version),
        );

        for file in RsGenerator
            .generate_protocol(&module, &RsOptions::default())
            .expect("the protocol generates")
        {
            let stem = file
                .path
                .to_str()
                .and_then(|path| path.strip_suffix(".rs"))
                .expect("a Rust file");

            folder.assert_up_to_date(format!("{stem}.generated.rs"), &file.text);
        }
    }
}
