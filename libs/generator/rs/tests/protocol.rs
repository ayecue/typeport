use std::path::Path;

use duplex_protocol::Definition;
use typedef_schema::{Version, VersionHistory};
use typeport_generator_core::{DefinitionGenerator, ModuleName, ProtocolModule, Role};
use typeport_generator_rs::{RsGenerator, RsOptions};

#[test]
fn should_resolve_runtime_imports_and_markers_for_each_role() {
    let source = r#"
        use core 1.0;
        protocol Echo = "echo" {
            client User { message Ping { text: string } -> string }
            provider Server { message Check { id: u32 } -> bool }
        }
    "#;
    let history =
        VersionHistory::<Definition>::from_sources("echo", &[(Version::new(1, 0), source)])
            .unwrap();
    let major = history.find_major(1).unwrap();
    let options = RsOptions {
        core: Some("runtime::protocol".into()),
        transport: Some("runtime::io".into()),
        channel: Some("runtime::calls".into()),
        client: Some("runtime::users".into()),
        provider: Some("runtime::servers".into()),
        ..RsOptions::default()
    };

    for (role, file, own_module, other_module) in [
        (Role::Client, "echo_v1_client.rs", "users", "servers"),
        (Role::Provider, "echo_v1_provider.rs", "servers", "users"),
    ] {
        let module = ProtocolModule::new(
            ModuleName::new("echo").with_major(1),
            major,
            role,
            "echo 1.0",
        );
        let files = RsGenerator.generate_protocol(&module, &options).unwrap();

        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, Path::new(file));

        let text = &files[0].text;

        for runtime in ["protocol", "io", "calls", own_module] {
            assert!(
                text.contains(&format!("\nuse runtime::{runtime}::")),
                "{text}"
            );
            assert!(text.contains(&format!(
                "\nconst _: () = runtime::{runtime}::GENERATED_CODE_1_0;\n"
            )));
        }

        assert!(!text.contains(&format!("runtime::{other_module}::")));
        assert!(!text.contains("duplex_"));
    }
}
