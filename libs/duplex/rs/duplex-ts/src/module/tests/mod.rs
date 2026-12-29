#[path = "support/mod.rs"]
mod support;

use duplex_protocol::{Definition, Role};
use typedef_schema::{SchemaLibrary, Version};

use self::support::SOURCE;
use crate::Module;

#[test]
fn should_generate_ts_role_module_with_default_and_overridden_package_imports() {
    let mut library = SchemaLibrary::new(Vec::new());
    let history = library
        .build_versions::<Definition>("ts_unit_echo", &[(Version::new(1, 0), SOURCE)])
        .expect("history builds");
    let major = history.find_major(1).expect("major 1 exists");

    let default_text = Module::generate_role(major, Role::Provider, "unit test").to_string();

    assert!(default_text.contains(
        "GENERATED_CODE_1_0 as DUPLEX_PROVIDER_1_0 } from \"@typeport/duplex-provider\""
    ));
    assert!(!default_text.contains("@typeport/duplex-client"));
    assert!(default_text.contains(
        "GENERATED_CODE_0_1 as TYPECAST_BINARY_0_1 } from \"@typeport/typecast-binary\""
    ));
    assert!(
        default_text
            .contains("GENERATED_CODE_0_1 as TYPEDEF_CORE_0_1 } from \"@typeport/typedef-core\"")
    );

    let custom_text = Module::generate_role(major, Role::Client, "unit test")
        .with_core("@custom/core")
        .with_transport("@custom/transport")
        .with_channel("@custom/channel")
        .with_client("@custom/client")
        .with_provider("@custom/provider")
        .with_typecast_binary("@custom/binary")
        .with_typedef_core("@custom/schema")
        .to_string();

    for package in ["core", "transport", "channel", "client", "binary", "schema"] {
        let specifier = format!("from \"@custom/{package}\";");
        let imports: Vec<_> = custom_text
            .lines()
            .filter(|line| line.ends_with(&specifier))
            .collect();

        assert_eq!(imports.len(), 2, "{package}: {imports:?}");
        assert!(!imports[0].contains("GENERATED_CODE_"));
        assert!(imports[1].starts_with("import { GENERATED_CODE_"));
    }

    assert!(!custom_text.contains("@custom/provider"));
    assert!(!custom_text.contains("@typeport/"));
}

#[test]
fn should_import_the_utf16_marker_from_the_configured_binary_package() {
    let mut library = SchemaLibrary::new(Vec::new());
    let source = SOURCE.replace("text: string", "text: string<utf16le>");
    let history = library
        .build_versions::<Definition>("echo", &[(Version::new(1, 0), &source)])
        .expect("UTF-16LE protocol parses");
    let major = history.find_major(1).unwrap();
    let text = Module::generate_role(major, Role::Provider, "echo 1.0")
        .with_provider("@custom/provider")
        .with_typecast_binary("@custom/binary")
        .to_string();

    assert!(text.contains(
        r#"import { GENERATED_CODE_0_6 as TYPECAST_BINARY_0_6 } from "@custom/binary";"#
    ));
    assert!(text.contains(
        r#"import { GENERATED_CODE_1_0 as DUPLEX_PROVIDER_1_0 } from "@custom/provider";"#
    ));
    assert!(!text.contains("@typeport/typecast-binary"));
    assert!(!text.contains("@typeport/duplex-provider"));
}

#[test]
fn should_generate_consecutive_major_migration_with_custom_module_paths() {
    let mut library = SchemaLibrary::new(Vec::new());
    let history = library
        .build_versions::<Definition>(
            "ts_unit_migration",
            &[(Version::new(1, 0), SOURCE), (Version::new(2, 0), SOURCE)],
        )
        .expect("two-major history builds");
    let older = history.find_major(1).expect("major 1 exists");
    let newer = history.find_major(2).expect("major 2 exists");

    let text = Module::generate_migration(older, newer, "@gen/old_mod", "@gen/new_mod", "unit")
        .to_string();

    assert!(text.contains("@gen/old_mod"));
    assert!(text.contains("@gen/new_mod"));
}

#[test]
fn should_generate_direct_multi_major_migration() {
    let mut lib_one = SchemaLibrary::new(Vec::new());
    let older = lib_one
        .build_versions::<Definition>("ts_gap_a", &[(Version::new(1, 0), SOURCE)])
        .expect("major 1 history");
    let mut lib_three = SchemaLibrary::new(Vec::new());
    let newer = lib_three
        .build_versions::<Definition>("ts_gap_b", &[(Version::new(3, 0), SOURCE)])
        .expect("major 3 history");
    let older_major = older.find_major(1).expect("major 1");
    let newer_major = newer.find_major(3).expect("major 3");

    let text =
        Module::generate_migration(older_major, newer_major, "@gen/one", "@gen/three", "unit")
            .to_string();

    assert!(text.contains("@gen/one"));
    assert!(text.contains("@gen/three"));
}

#[test]
#[should_panic(expected = "the older major precedes the newer major")]
fn should_reject_reversed_migration_majors_with_documented_panic() {
    let mut lib_one = SchemaLibrary::new(Vec::new());
    let older = lib_one
        .build_versions::<Definition>("ts_gap_a", &[(Version::new(1, 0), SOURCE)])
        .expect("major 1 history");
    let mut lib_three = SchemaLibrary::new(Vec::new());
    let newer = lib_three
        .build_versions::<Definition>("ts_gap_b", &[(Version::new(3, 0), SOURCE)])
        .expect("major 3 history");
    let major_one = older.find_major(1).expect("major 1");
    let major_three = newer.find_major(3).expect("major 3");

    let _ = Module::generate_migration(major_three, major_one, "@gen/three", "@gen/one", "unit");
}

#[test]
#[should_panic(expected = "1.0 declares a protocol")]
fn should_reject_role_generation_for_definition_without_protocol() {
    let mut library = SchemaLibrary::new(Vec::new());
    let history = library
        .build_versions::<Definition>(
            "ts_no_protocol",
            &[(
                Version::new(1, 0),
                "use core 1.0;\nstruct Only { value: u32 }",
            )],
        )
        .expect("schema history builds");
    let major = history.find_major(1).expect("major 1 exists");

    let _ = Module::generate_role(major, Role::Provider, "unit");
}
