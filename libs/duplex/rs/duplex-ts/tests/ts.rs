use std::path::Path;

use duplex_test_support::generated::{GeneratedFolder, load_major};
use typeport_generator_core::{DefinitionGenerator, ModuleName, ProtocolModule, Role};
use typeport_generator_ts::{TsGenerator, TsOptions};

#[test]
fn should_generate_the_echo_protocols_for_both_peers() {
    let folder = Path::new(env!("DUPLEX_TS")).join("duplex-driver-worker/test/support");
    let files = GeneratedFolder::create_typescript(folder.clone(), "duplex-ts");
    let options = TsOptions::default().with_suffix(".generated");

    for name in ["echo", "offered-echo"] {
        let major = load_major(folder.join(name), 1);

        for role in [Role::Client, Role::Provider] {
            let module = ProtocolModule::new(
                ModuleName::new(name),
                major,
                role,
                format!("{name} {}", major.latest().version),
            );

            for file in TsGenerator
                .generate_protocol(&module, &options)
                .expect("the protocol generates")
            {
                files.assert_up_to_date(&file.path, &file.text);
            }
        }
    }
}
