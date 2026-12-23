use std::path::Path;

use duplex_protocol::{Definition, Role};
use duplex_rs::BindingError;
use duplex_test_support::fixtures::resolve_definition_path;
use duplex_test_support::generation::{OutputFolder, load_major};
use typedef_schema::{MinorVersionTable, Schema, SchemaLibrary, Version, VersionHistory};
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, GenerationError, ModuleName, OutputFile,
    ProtocolMigrationModule, ProtocolModule, SchemaModule,
};
use typeport_generator_rs::{RsGenerator, RsOptions};

fn generate_schema(folder: &Path, module: &str) -> OutputFile {
    let history = VersionHistory::<Schema>::load(folder).expect("the schema loads");
    let version = history.latest().expect("the schema has a version");
    let module = SchemaModule::new(
        ModuleName::new(module),
        &version.definition,
        &version.additions,
        format!("{} {}", history.name(), version.version),
    )
    .with_codecs(CodecSet::new(["binary"]))
    .with_encoding_revision(version.encoding_revision);

    RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .expect("the schema generates")
        .remove(0)
}

fn create_protocol_module<'a>(
    module: &str,
    folder: &str,
    major: MinorVersionTable<'a, Definition>,
    role: Role,
) -> ProtocolModule<'a> {
    let source = format!("{folder} {}", major.latest().version);

    ProtocolModule::new(ModuleName::new(module), major, role, source)
}

fn assert_fixture(module: &str, text: &str) {
    OutputFolder::create_rust_fixtures().assert_up_to_date(format!("{module}.generated.rs"), text);
}

fn assert_protocol(module: &str, folder: &str, major: u16, role: Role) {
    let major = load_major(resolve_definition_path(folder), major);
    let file = RsGenerator
        .generate_protocol(
            &create_protocol_module(module, folder, major, role),
            &RsOptions::default(),
        )
        .expect("the protocol generates")
        .remove(0);
    let stem = file
        .path
        .to_str()
        .and_then(|path| path.strip_suffix(".rs"))
        .expect("a Rust file");

    assert_fixture(stem, &file.text);
}

#[test]
fn should_generate_the_core_definition_for_the_rust_core() {
    let file = generate_schema(&Path::new(env!("DUPLEX")).join("core"), "definition");

    GeneratedFixture::with_path(
        "core",
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/definition.generated.rs"),
        "UPDATE_RS",
        "duplex-core",
    )
    .assert_up_to_date(&file.text);
}

#[test]
fn should_generate_the_calculator_modules_for_the_rust_tests() {
    assert_protocol("calculator", "calculator", 1, Role::Provider);
    assert_protocol("calculator", "calculator", 1, Role::Client);
    assert_protocol("calculator_v2", "calculator", 2, Role::Provider);
}

#[test]
fn should_generate_the_calculator_migration_for_the_rust_tests() {
    let [older, newer] =
        [1, 2].map(|major| load_major(resolve_definition_path("calculator"), major));
    let migration = ProtocolMigrationModule {
        older: create_protocol_module("calculator", "calculator", older, Role::Provider),
        newer: create_protocol_module("calculator_v2", "calculator", newer, Role::Provider),
        source: format!(
            "calculator {} and {}",
            older.latest().version,
            newer.latest().version
        ),
    };
    let files = RsGenerator
        .generate_protocol_migration(&migration, &RsOptions::default())
        .expect("the migration generates");

    // The migration also writes calculator 1's module, which the calculator test generates.
    let [_, migration_file] = files.as_slice() else {
        panic!("the module of calculator 1 and the migration");
    };

    assert_eq!(
        migration_file.path,
        Path::new("calculator_provider_migration.rs"),
        "the migration module"
    );
    assert_fixture("calculator_provider_migration", &migration_file.text);
}

#[test]
fn should_generate_the_peer_modules_for_the_rust_tests() {
    assert_protocol("login", "login", 1, Role::Provider);
    assert_protocol("login", "login", 1, Role::Client);
    assert_protocol("vault", "vault", 1, Role::Provider);
    assert_protocol("vault", "vault", 1, Role::Client);
    assert_protocol("legacy", "legacy", 1, Role::Provider);
    assert_protocol("legacy", "legacy", 1, Role::Client);
    assert_protocol("sensor", "tags", 1, Role::Provider);
    assert_protocol("sensor", "tags", 1, Role::Client);
}

#[test]
fn should_generate_no_router_for_a_peer_that_handles_nothing() {
    let major = load_major(resolve_definition_path("login"), 1);
    let file = RsGenerator
        .generate_protocol(
            &create_protocol_module("login", "login", major, Role::Client),
            &RsOptions::default(),
        )
        .expect("the protocol generates")
        .remove(0);

    assert!(!file.text.contains("MemberRouter"), "{}", file.text);
    assert!(!file.text.contains("attach_dispatch"), "{}", file.text);
}

#[test]
fn should_generate_the_send_trait_of_the_local_peer_only() {
    let generate = |role| {
        let major = load_major(resolve_definition_path("calculator"), 1);

        RsGenerator
            .generate_protocol(
                &create_protocol_module("calculator", "calculator", major, role),
                &RsOptions::default(),
            )
            .expect("the protocol generates")
            .remove(0)
            .text
    };
    let provider_module = generate(Role::Provider);
    let client_module = generate(Role::Client);

    assert!(
        provider_module.contains("pub trait CalculatorChannel"),
        "{provider_module}"
    );
    assert!(
        !provider_module.contains("UserChannel"),
        "{provider_module}"
    );
    assert!(
        client_module.contains("pub trait UserChannel"),
        "{client_module}"
    );
    assert!(
        !client_module.contains("CalculatorChannel"),
        "{client_module}"
    );
}

#[test]
fn should_generate_the_layouts_schema_for_the_rust_tests() {
    assert_fixture(
        "layouts",
        &generate_schema(&resolve_definition_path("layouts"), "layouts").text,
    );
}

#[test]
fn should_generate_the_measure_protocol_and_the_schema_it_imports_for_the_rust_tests() {
    assert_fixture(
        "units",
        &generate_schema(&resolve_definition_path("units"), "units").text,
    );
    assert_protocol("measure", "measure", 1, Role::Provider);
}

#[test]
fn should_generate_the_hooks_protocol_and_the_schema_it_aliases_for_the_rust_tests() {
    assert_fixture(
        "releases",
        &generate_schema(&resolve_definition_path("releases"), "releases").text,
    );
    assert_protocol("hooks", "hooks", 1, Role::Provider);
    assert_protocol("hooks", "hooks", 1, Role::Client);
}

#[test]
fn should_select_string_layouts_for_standalone_protocol_payloads() {
    let versions = SchemaLibrary::new(Vec::new())
        .build_versions::<Definition>(
            "text",
            &[(
                Version::new(1, 0),
                r#"
            use core 1.0;
            protocol Text = "text" {
                open string<utf16le>;
                ack string<utf16le>;
                provider Server {
                    message Send { body: string<utf16le>, lines: Stream<string<utf16le>> }
                        -> Stream(string<utf16le>, string<utf16le>)<string<utf16le>>
                }
                client Browser {}
            }
        "#,
            )],
        )
        .unwrap();
    let major = versions.find_major(1).unwrap();
    for role in [Role::Client, Role::Provider] {
        let file = RsGenerator
            .generate_protocol(
                &create_protocol_module("text", "text", major, role),
                &RsOptions::default(),
            )
            .unwrap()
            .remove(0);
        for segment in [
            "OPEN",
            "ACK",
            "MESSAGE_ITEM",
            "RESPONSE_START",
            "RESPONSE_ITEM",
            "RESPONSE_END",
        ] {
            assert!(
                file.text.contains(&format!("const {segment}_LAYOUT:")),
                "{segment}"
            );
        }
        assert!(file.text.contains("StringLayout::Utf16Le"));
        for runtime in ["duplex_core", "typecast_core", "typecast_binary"] {
            assert!(
                file.text
                    .contains(&format!("{runtime}::GENERATED_CODE_0_6"))
            );
        }
    }
}

#[test]
fn should_keep_request_views_distinct_from_declared_types() {
    let versions = SchemaLibrary::new(Vec::new())
        .build_versions::<Definition>(
            "search",
            &[(
                Version::new(1, 0),
                r#"
                use core 1.0;
                protocol Search = "search" {
                    provider Index {
                        message Lookup { key: string } -> LookupRef
                    }
                    client Browser {}
                }
                struct LookupRef { id: u32 }
            "#,
            )],
        )
        .expect("the protocol parses");
    let major = versions.find_major(1).unwrap();
    let file = RsGenerator
        .generate_protocol(
            &create_protocol_module("search", "search", major, Role::Provider),
            &RsOptions::default(),
        )
        .unwrap()
        .remove(0);

    assert!(file.text.contains("struct LookupRef {"));
    assert!(!file.text.contains("struct LookupRef<'"));
    assert!(file.text.contains("struct LookupRef2<'a>"));
    assert!(file.text.contains("type Ref<'a> = LookupRef2<'a>"));
    assert!(file.text.contains("impl RequestMessage for Lookup"));
    assert!(file.text.contains("GENERATED_CODE_0_6"));
}

#[test]
fn should_report_the_typed_error_of_a_role_of_a_major_without_a_protocol() {
    let versions = SchemaLibrary::new(Vec::new())
        .build_versions::<Definition>(
            "shapes",
            &[(
                Version::new(1, 0),
                "use core 1.0;\nstruct Shape { sides: u8 }",
            )],
        )
        .expect("the protocol parses");
    let module = create_protocol_module(
        "shapes",
        "shapes",
        versions.find_major(1).expect("major 1"),
        Role::Provider,
    );

    let error = RsGenerator
        .generate_protocol(&module, &RsOptions::default())
        .expect_err("the role of a major without a protocol");

    let GenerationError::Generator(source) = &error else {
        panic!("the generator's typed error: {error:?}");
    };

    assert_eq!(
        source.downcast_ref::<BindingError>(),
        Some(&BindingError::NoProtocol(Version::new(1, 0)))
    );
    assert_eq!(error.to_string(), "1.0 declares no protocol");
}
