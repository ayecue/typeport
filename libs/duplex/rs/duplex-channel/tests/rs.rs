use std::path::Path;

use duplex_protocol::{Definition, Role};
use duplex_rs::BindingError;
use duplex_test_support::generation::DefinitionFixture;
use typedef_schema::{SchemaLibrary, Version};
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{DefinitionGenerator, GenerationError, ProtocolMigrationModule};
use typeport_generator_rs::{RsGenerator, RsOptions};

use crate::support::rs::RsFixture;

#[test]
fn should_generate_the_core_definition_for_the_rust_core() {
    let (definition, codec) = RsFixture::generate_split_schema(
        &Path::new(env!("DUPLEX")).join("core"),
        "definition",
        "codec",
        "crate::definition",
    );

    for forbidden in [
        "typecast_core",
        "typecast_binary",
        "typecast_stream",
        "BinaryReader",
        "BinaryWriter",
        "Encode<",
        "Decode<",
        "BorrowDecode<",
        "ValidatedDecode<",
    ] {
        assert!(
            !definition.text.contains(forbidden),
            "pure core definition must not reference {forbidden}"
        );
    }

    GeneratedFixture::with_path(
        "core",
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../duplex-core/src/definition.generated.rs"),
        "UPDATE_RS",
        "duplex-channel",
    )
    .assert_up_to_date(&definition.text);
    GeneratedFixture::with_path(
        "core wire codec",
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../duplex-transport/src/codec/codec.generated.rs"),
        "UPDATE_RS",
        "duplex-channel",
    )
    .assert_up_to_date(&codec.text);
}

#[test]
fn should_generate_tracking() {
    RsFixture::assert_protocol("tracking", "tracking", 1, Role::Provider);
    RsFixture::assert_protocol("tracking", "tracking", 1, Role::Client);
}

#[test]
fn should_generate_flattened_text_and_lists_for_the_rust_tests() {
    RsFixture::assert_protocol("explorer", "explorer", 1, Role::Provider);
    RsFixture::assert_protocol("explorer", "explorer", 1, Role::Client);
}

#[test]
fn should_generate_the_calculator_modules_for_the_rust_tests() {
    RsFixture::assert_protocol("calculator", "calculator", 1, Role::Provider);
    RsFixture::assert_protocol("calculator", "calculator", 1, Role::Client);
    RsFixture::assert_protocol("calculator_v2", "calculator", 2, Role::Provider);
}

#[test]
fn should_generate_the_calculator_migration_for_the_rust_tests() {
    let [older, newer] = [1, 2].map(|major| DefinitionFixture::load_major("calculator", major));
    let migration = ProtocolMigrationModule {
        older: RsFixture::create_protocol_module("calculator", "calculator", older, Role::Provider),
        newer: RsFixture::create_protocol_module(
            "calculator_v2",
            "calculator",
            newer,
            Role::Provider,
        ),
        source: format!(
            "calculator {} and {}",
            older.latest().version,
            newer.latest().version
        ),
        manual: false,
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
    RsFixture::assert_fixture(
        "calculator",
        "calculator_provider_migration",
        &migration_file.text,
    );

    let options = RsOptions {
        core: Some("runtime::shared".to_owned()),
        transport: Some("runtime::io".to_owned()),
        channel: Some("runtime::calls".to_owned()),
        provider: Some("runtime::server".to_owned()),
        ..RsOptions::default()
    };
    let renamed = RsGenerator
        .generate_protocol_migration(&migration, &options)
        .unwrap()
        .remove(1)
        .text;

    assert!(renamed.contains("use runtime::io::Driver;"));
    assert!(renamed.contains("use runtime::server::MigrationFailure;"));
    assert!(renamed.contains("runtime::server::Migration<C>"));
    assert!(renamed.contains("MigrationFailure::convert("));
    assert!(renamed.contains(".map_err(MigrationFailure::from_codec)"));
    assert!(renamed.contains(".map_err(|_| ErrorCode::MalformedMessage)"));
    assert!(renamed.contains("let value = self.0.migrate_add(value)?;"));
    assert!(!renamed.contains("duplex_"));
}

#[test]
fn should_generate_the_peer_modules_for_the_rust_tests() {
    RsFixture::assert_protocol("login", "login", 1, Role::Provider);
    RsFixture::assert_protocol("login", "login", 1, Role::Client);
    RsFixture::assert_protocol("vault", "vault", 1, Role::Provider);
    RsFixture::assert_protocol("vault", "vault", 1, Role::Client);
    RsFixture::assert_protocol("legacy", "legacy", 1, Role::Provider);
    RsFixture::assert_protocol("legacy", "legacy", 1, Role::Client);
    RsFixture::assert_protocol("sensor", "tags", 1, Role::Provider);
    RsFixture::assert_protocol("sensor", "tags", 1, Role::Client);
}

#[test]
fn should_generate_no_router_for_a_peer_that_handles_nothing() {
    let major = DefinitionFixture::load_major("login", 1);
    let file = RsGenerator
        .generate_protocol(
            &RsFixture::create_protocol_module("login", "login", major, Role::Client),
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
        let major = DefinitionFixture::load_major("calculator", 1);

        RsGenerator
            .generate_protocol(
                &RsFixture::create_protocol_module("calculator", "calculator", major, role),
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
    RsFixture::assert_fixture(
        "schema",
        "layouts",
        &RsFixture::generate_schema(&DefinitionFixture::resolve_path("layouts"), "layouts").text,
    );
}

#[test]
fn should_generate_the_measure_protocol_and_the_schema_it_imports_for_the_rust_tests() {
    RsFixture::assert_fixture(
        "schema",
        "units",
        &RsFixture::generate_schema(&DefinitionFixture::resolve_path("units"), "units").text,
    );
    RsFixture::assert_protocol("measure", "measure", 1, Role::Provider);
}

#[test]
fn should_generate_the_hooks_protocol_and_the_schema_it_aliases_for_the_rust_tests() {
    RsFixture::assert_fixture(
        "schema",
        "releases",
        &RsFixture::generate_schema(&DefinitionFixture::resolve_path("releases"), "releases").text,
    );
    RsFixture::assert_protocol("hooks", "hooks", 1, Role::Provider);
    RsFixture::assert_protocol("hooks", "hooks", 1, Role::Client);
}

#[test]
fn should_select_string_layouts_for_standalone_protocol_payloads() {
    let versions = SchemaLibrary::new(Vec::new())
        .build_versions::<Definition>(
            "text",
            &[(
                Version::new(1, 0),
                r#"
            use core 2.0;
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
                &RsFixture::create_protocol_module("text", "text", major, role),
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

        let package = match role {
            Role::Client => "duplex_client",
            Role::Provider => "duplex_provider",
        };

        for runtime in [
            "typecast_core",
            "typecast_binary",
            "duplex_core",
            "duplex_transport",
            "duplex_channel",
            package,
        ] {
            assert!(
                file.text
                    .contains(&format!("{runtime}::GENERATED_CODE_1_0"))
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
                use core 2.0;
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
            &RsFixture::create_protocol_module("search", "search", major, Role::Provider),
            &RsOptions::default(),
        )
        .unwrap()
        .remove(0);

    assert!(file.text.contains("struct LookupRef {"));
    assert!(!file.text.contains("struct LookupRef<'"));
    assert!(file.text.contains("struct LookupRef2<'a>"));
    assert!(file.text.contains("type Ref<'a> = LookupRef2<'a>"));
    assert!(file.text.contains("impl RequestMessage for Lookup"));
    assert!(file.text.contains("duplex_provider::GENERATED_CODE_1_0"));
}

#[test]
fn should_report_the_typed_error_of_a_role_of_a_major_without_a_protocol() {
    let versions = SchemaLibrary::new(Vec::new())
        .build_versions::<Definition>(
            "shapes",
            &[(
                Version::new(1, 0),
                "use core 2.0;\nstruct Shape { sides: u8 }",
            )],
        )
        .expect("the protocol parses");
    let module = RsFixture::create_protocol_module(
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

#[test]
fn should_generate_adjacent_provider_migrations_for_a_common_listener() {
    use duplex_test_support::generation::OutputFolder;

    let source = r#"
        use core 2.0;
        protocol Inquiry = "inquiry" {
            provider Provider { message Ask { value: u32 } -> u32 }
            client Client { message Confirm { value: u32 } -> bool }
        }
    "#;
    let versions = SchemaLibrary::new(Vec::new())
        .build_versions::<Definition>(
            "inquiry",
            &[1, 2, 3].map(|major| (Version::new(major, 0), source)),
        )
        .unwrap();
    let folder = OutputFolder::create_rust("duplex-test-support", "src/fixtures/inquiry");
    let module = |major, role| {
        RsFixture::create_protocol_module(
            &format!("inquiry_v{major}"),
            "inquiry",
            versions.find_major(major).unwrap(),
            role,
        )
    };
    let mut files = RsGenerator
        .generate_protocol(&module(1, Role::Client), &RsOptions::default())
        .unwrap();

    files.extend(
        RsGenerator
            .generate_protocol(&module(3, Role::Provider), &RsOptions::default())
            .unwrap(),
    );
    for major in [1, 2] {
        let migration = ProtocolMigrationModule {
            older: module(major, Role::Provider),
            newer: module(major + 1, Role::Provider),
            source: format!("inquiry {major} and {}", major + 1),
            manual: false,
        };

        files.extend(
            RsGenerator
                .generate_protocol_migration(&migration, &RsOptions::default())
                .unwrap(),
        );
    }

    for file in files {
        folder.assert_up_to_date(file.path.with_extension("generated.rs"), file.text);
    }
}

#[test]
fn should_generate_the_job_modules_for_the_handler_tests() {
    use duplex_test_support::generation::OutputFolder;

    let versions = SchemaLibrary::new(Vec::new())
        .build_versions::<Definition>(
            "jobs",
            &[(
                Version::new(1, 0),
                r#"
                use core 2.0;
                protocol Jobs = "jobs" {
                    provider Worker {
                        message Run { number: u32 } -> Result<u32, JobFailure>
                        message Count { to: u32 } -> Result<Stream(_, u32)<u32>, JobFailure>
                        message Check {} -> bool
                    }
                    client Caller {
                        message Confirm { number: u32 } -> Result<u32, JobFailure>
                    }
                }
                enum JobFailure { Panic, ThreadEnd, Refusal }
            "#,
            )],
        )
        .expect("the protocol parses");
    let folder = OutputFolder::create_rust("duplex-test-support", "src/fixtures/jobs");

    for role in [Role::Client, Role::Provider] {
        for file in RsGenerator
            .generate_protocol(
                &RsFixture::create_protocol_module(
                    "jobs",
                    "jobs",
                    versions.find_major(1).expect("major 1"),
                    role,
                ),
                &RsOptions::default(),
            )
            .expect("the protocol generates")
        {
            folder.assert_up_to_date(file.path.with_extension("generated.rs"), file.text);
        }
    }
}

#[test]
fn should_select_only_the_renamed_local_role() {
    let major = DefinitionFixture::load_major("calculator", 1);
    let options = RsOptions {
        core: Some("runtime::shared".to_owned()),
        transport: Some("runtime::io".to_owned()),
        channel: Some("runtime::calls".to_owned()),
        client: Some("runtime::caller".to_owned()),
        provider: Some("runtime::server".to_owned()),
        ..RsOptions::default()
    };

    for (role, local, remote, channel) in [
        (Role::Client, "caller", "server", "ClientChannel"),
        (Role::Provider, "server", "caller", "ProviderChannel"),
    ] {
        let file = RsGenerator
            .generate_protocol(
                &RsFixture::create_protocol_module("calculator", "calculator", major, role),
                &options,
            )
            .unwrap()
            .remove(0);

        for package in ["shared", "io", "calls", local] {
            assert!(
                file.text
                    .contains(&format!("runtime::{package}::GENERATED_CODE_1_0"))
            );
        }

        assert!(file.text.contains("use runtime::calls::{"));
        assert!(file.text.contains("use runtime::io::Driver;"));
        assert!(file.text.contains("runtime::io::Error"));
        assert!(
            file.text
                .contains(&format!("use runtime::{local}::{channel};"))
        );
        assert!(!file.text.contains(&format!("runtime::{remote}")));
        assert!(!file.text.contains("duplex_"));
    }
}
