use std::path::Path;

use duplex_protocol::Definition;
use duplex_test_support::generation::{DefinitionFixture, OutputFolder};
use typedef_schema::{Version, VersionHistory};
use typeport_generator_core::{
    DefinitionGenerator, ModuleName, ProtocolMigrationModule, ProtocolModule, Role,
};
use typeport_generator_ts::{
    DUPLEX_CHANNEL, DUPLEX_CLIENT, DUPLEX_CORE, DUPLEX_PROVIDER, DUPLEX_TRANSPORT, TsGenerator,
    TsOptions,
};

use crate::support::schema::{AliasFixture, PeerFixture};

#[test]
fn should_preserve_schema_names_that_collide_with_imports_and_pattern_constants() {
    let source = AliasFixture::create_source("Initial");
    let updated = AliasFixture::create_source("Initial, Added");
    let history = VersionHistory::<Definition>::from_sources(
        "aliases",
        &[
            (Version::new(1, 0), &source),
            (Version::new(1, 1), &updated),
        ],
    )
    .expect("the aliases protocol parses");
    let module = ProtocolModule::new(
        ModuleName::new("aliases"),
        history.find_major(1).expect("major 1 exists"),
        Role::Provider,
        "aliases 1.1".to_owned(),
    );
    let options = TsOptions::default()
        .with_package(DUPLEX_PROVIDER, "../src/index.js")
        .with_suffix(".generated");
    let files = TsGenerator
        .generate_protocol(&module, &options)
        .expect("the provider module generates");

    OutputFolder::create_typescript_package("duplex-provider", "test")
        .assert_up_to_date(&files[0].path, &files[0].text);
}

#[test]
fn should_generate_the_echo_protocols_for_both_peers() {
    let folder = Path::new(env!("DUPLEX_TS")).join("duplex-transport-worker/test/support");
    let files = OutputFolder::create_typescript(folder.clone(), "duplex-ts");
    let options = TsOptions::default().with_suffix(".generated");

    for name in ["echo", "offered-echo"] {
        let major = DefinitionFixture::load_major_from(folder.join(name), 1);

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

#[test]
fn should_alias_colliding_role_base_imports_when_peers_are_named_client_and_provider() {
    let history = VersionHistory::<Definition>::from_sources(
        "peers",
        &[(Version::new(1, 0), PeerFixture::SOURCE)],
    )
    .expect("the peers protocol parses");
    let major = history.find_major(1).expect("major 1 exists");

    let client_options = TsOptions::default()
        .with_package(DUPLEX_CLIENT, "../src/index.js")
        .with_suffix(".generated");
    let client_module = ProtocolModule::new(
        ModuleName::new("peers"),
        major,
        Role::Client,
        "peers 1.0".to_owned(),
    );
    let client_files = TsGenerator
        .generate_protocol(&client_module, &client_options)
        .expect("the client module generates");

    assert_eq!(client_files.len(), 1);
    assert!(
        client_files[0]
            .text
            .contains("ClientChannel as DuplexClientChannel"),
        "colliding ClientChannel import must be aliased:\n{}",
        client_files[0].text
    );
    assert!(
        client_files[0]
            .text
            .contains("export class ClientChannel extends DuplexClientChannel<"),
        "generated public ClientChannel name must be preserved:\n{}",
        client_files[0].text
    );
    assert!(
        client_files[0].text.contains("GENERATED_CODE_1_0"),
        "generated client must import GENERATED_CODE_1_0:\n{}",
        client_files[0].text
    );
    OutputFolder::create_typescript_package("duplex-client", "test")
        .assert_up_to_date(&client_files[0].path, &client_files[0].text);

    let provider_options = TsOptions::default()
        .with_package(DUPLEX_PROVIDER, "../src/index.js")
        .with_suffix(".generated");
    let provider_module = ProtocolModule::new(
        ModuleName::new("peers"),
        major,
        Role::Provider,
        "peers 1.0".to_owned(),
    );
    let provider_files = TsGenerator
        .generate_protocol(&provider_module, &provider_options)
        .expect("the provider module generates");

    assert_eq!(provider_files.len(), 1);
    assert!(
        provider_files[0]
            .text
            .contains("ProviderChannel as DuplexProviderChannel"),
        "colliding ProviderChannel import must be aliased:\n{}",
        provider_files[0].text
    );
    assert!(
        provider_files[0]
            .text
            .contains("export class ProviderChannel extends DuplexProviderChannel<"),
        "generated public ProviderChannel name must be preserved:\n{}",
        provider_files[0].text
    );
    assert!(
        provider_files[0].text.contains("GENERATED_CODE_1_0"),
        "generated provider must import GENERATED_CODE_1_0:\n{}",
        provider_files[0].text
    );
    OutputFolder::create_typescript_package("duplex-provider", "test")
        .assert_up_to_date(&provider_files[0].path, &provider_files[0].text);
}

#[test]
fn should_resolve_the_shared_packages_and_only_the_selected_role() {
    let major = DefinitionFixture::load_major("calculator", 1);
    let options = TsOptions::default()
        .with_package(DUPLEX_CORE, "./core.js")
        .with_package(DUPLEX_TRANSPORT, "./transport.js")
        .with_package(DUPLEX_CHANNEL, "./channel.js")
        .with_package(DUPLEX_CLIENT, "./client.js")
        .with_package(DUPLEX_PROVIDER, "./provider.js");

    for role in [Role::Client, Role::Provider] {
        let module = ProtocolModule::new(
            ModuleName::new("calculator"),
            major,
            role,
            format!("calculator {}", major.latest().version),
        );
        let files = TsGenerator
            .generate_protocol(&module, &options)
            .expect("the calculator module generates");
        let text = &files[0].text;

        for package in ["core", "transport", "channel", role.keyword()] {
            let name = package.to_ascii_uppercase();

            assert!(text.contains(&format!(
                "GENERATED_CODE_1_0 as DUPLEX_{name}_1_0 }} from \"./{package}.js\""
            )));
        }

        assert!(text.contains("import type { Transport } from \"./transport.js\""));
        assert!(text.lines().any(
            |line| line.starts_with("import { Router, type NextHandler,")
                && line.ends_with("from \"./channel.js\";")
        ));
        assert!(!text.contains(&format!("from \"./{}.js\"", role.remote_role().keyword())));
        assert!(!text.contains("@typeport/duplex-"));
    }
}

#[test]
fn should_generate_open_metadata_for_partial_handshakes() {
    const DENIAL: &str = "enum Denial { Expired }";

    let options = TsOptions::default()
        .with_package(DUPLEX_CLIENT, "../src/index.js")
        .with_suffix(".generated");
    let fixtures = OutputFolder::create_typescript_package("duplex-client", "test");

    for (name, declarations, has_open, types) in [
        ("open", "open bool?;", true, ""),
        ("ack", "ack string;", false, ""),
        ("refusal", "refuse Denial;", false, DENIAL),
        ("ack-refusal", "ack string; refuse Denial;", false, DENIAL),
        ("open-ack", "open bool?; ack string;", true, ""),
        ("open-refusal", "open bool?; refuse Denial;", true, DENIAL),
    ] {
        let source = format!(
            r#"use core 1.0;
protocol Access = "{name}" {{
    {declarations}
    client Member {{}}
    provider Service {{}}
}}
{types}"#
        );
        let history =
            VersionHistory::<Definition>::from_sources(name, &[(Version::new(1, 0), &source)])
                .expect("the handshake protocol parses");
        let major = history.find_major(1).expect("major 1 exists");

        for role in [Role::Client, Role::Provider] {
            let module = ProtocolModule::new(
                ModuleName::new(name),
                major,
                role,
                format!("{name} {}", major.latest().version),
            );
            let files = TsGenerator
                .generate_protocol(&module, &options)
                .expect("the handshake module generates");
            let file = &files[0];

            assert!(
                file.text
                    .contains(&format!("static readonly hasOpen = {has_open};")),
                "{name} {role:?}"
            );
            assert!(
                file.text
                    .contains("declare static readonly payloads?: HandshakePayloadDescriptor<")
            );
            for (sender, payload) in [
                (Role::Client, "Open"),
                (Role::Provider, "Ack"),
                (Role::Provider, "Refusal"),
            ] {
                assert_eq!(
                    file.text.contains(&format!("static write{payload}(")),
                    sender == role,
                    "{name} {role:?} write{payload}"
                );
                assert_eq!(
                    file.text.contains(&format!("static read{payload}(")),
                    sender != role,
                    "{name} {role:?} read{payload}"
                );
            }

            if role == Role::Client {
                fixtures.assert_up_to_date(&file.path, &file.text);
            }
        }
    }
}

#[test]
fn should_generate_single_role_login_fixtures_for_client_and_provider_packages() {
    let major = DefinitionFixture::load_major("login", 1);

    let client_options = TsOptions::default()
        .with_package(DUPLEX_CLIENT, "../src/index.js")
        .with_suffix(".generated");
    let client_module = ProtocolModule::new(
        ModuleName::new("login"),
        major,
        Role::Client,
        format!("login {}", major.latest().version),
    );
    let client_files = TsGenerator
        .generate_protocol(&client_module, &client_options)
        .expect("login client generates");

    OutputFolder::create_typescript_package("duplex-client", "test")
        .assert_up_to_date(&client_files[0].path, &client_files[0].text);

    let provider_options = TsOptions::default()
        .with_package(DUPLEX_PROVIDER, "../src/index.js")
        .with_suffix(".generated");
    let provider_module = ProtocolModule::new(
        ModuleName::new("login"),
        major,
        Role::Provider,
        format!("login {}", major.latest().version),
    );
    let provider_files = TsGenerator
        .generate_protocol(&provider_module, &provider_options)
        .expect("login provider generates");

    OutputFolder::create_typescript_package("duplex-provider", "test")
        .assert_up_to_date(&provider_files[0].path, &provider_files[0].text);
}

#[test]
fn should_emit_only_older_client_module_without_migration_adapter_for_client_targets() {
    let older = DefinitionFixture::load_major("calculator", 1);
    let newer = DefinitionFixture::load_major("calculator", 2);
    let migration = ProtocolMigrationModule {
        older: ProtocolModule::new(
            ModuleName::new("calculator"),
            older,
            Role::Client,
            format!("calculator {}", older.latest().version),
        ),
        newer: ProtocolModule::new(
            ModuleName::new("calculator").with_major(2),
            newer,
            Role::Client,
            format!("calculator {}", newer.latest().version),
        ),
        source: format!(
            "calculator {} and {}",
            older.latest().version,
            newer.latest().version
        ),
    };
    let options = TsOptions::default().with_suffix(".generated");
    let files = TsGenerator
        .generate_protocol_migration(&migration, &options)
        .expect("client migration target generates older client module only");

    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, Path::new("calculator.client.generated.ts"));
}

#[test]
fn should_reference_each_major_protocol_name_when_a_migration_renames_the_protocol() {
    const OLDER_SOURCE: &str = r#"
use core 1.0;

protocol FirstName = "rename-test" {
    provider Service {
        message Ping {}
    }

    client Caller {}
}
"#;
    const NEWER_SOURCE: &str = r#"
use core 1.0;

protocol SecondName = "rename-test" {
    provider Service {
        message Ping {}
    }

    client Caller {}
}
"#;

    let history = VersionHistory::<Definition>::from_sources(
        "rename-test",
        &[
            (Version::new(1, 0), OLDER_SOURCE),
            (Version::new(2, 0), NEWER_SOURCE),
        ],
    )
    .expect("the renamed protocol history parses");
    let older = history.find_major(1).expect("major 1 exists");
    let newer = history.find_major(2).expect("major 2 exists");
    let older_module = ProtocolModule::new(
        ModuleName::new("rename-test").with_major(1),
        older,
        Role::Provider,
        "rename-test 1.0".to_owned(),
    );
    let newer_module = ProtocolModule::new(
        ModuleName::new("rename-test"),
        newer,
        Role::Provider,
        "rename-test 2.0".to_owned(),
    );
    let options = TsOptions::default()
        .with_package(DUPLEX_TRANSPORT, "./transport.js")
        .with_suffix(".generated");
    let newer_files = TsGenerator
        .generate_protocol(&newer_module, &options)
        .expect("the newer provider module generates");
    let migration = ProtocolMigrationModule {
        older: older_module,
        newer: newer_module,
        source: "rename-test 1.0 and 2.0".to_owned(),
    };
    let files = TsGenerator
        .generate_protocol_migration(&migration, &options)
        .expect("the provider migration generates");

    assert_eq!(files.len(), 2);
    assert!(
        files[1]
            .text
            .contains("import { ChannelError } from \"./transport.js\";")
    );
    assert!(!files[1].text.contains(DUPLEX_CLIENT));
    for package in [
        DUPLEX_CORE,
        "./transport.js",
        DUPLEX_CHANNEL,
        DUPLEX_PROVIDER,
    ] {
        assert!(files[1].text.lines().any(|line| {
            line.starts_with("import { GENERATED_CODE_1_0 as ")
                && line.ends_with(&format!("from \"{package}\";"))
        }));
    }

    assert!(
        files[1]
            .text
            .contains("import * as older from \"./rename-test.v1.provider.generated.js\";")
    );
    assert!(
        files[1]
            .text
            .contains("import * as newer from \"./rename-test.provider.generated.js\";")
    );
    assert!(
        files[0].text.contains("export const FirstName ="),
        "older module must export FirstName:\n{}",
        files[0].text
    );
    assert!(
        newer_files[0].text.contains("export const SecondName ="),
        "newer module must export SecondName:\n{}",
        newer_files[0].text
    );
    assert!(
        files[1].text.contains(
            "export abstract class SecondNameMigration1 extends Migration<typeof older.FirstName, typeof newer.SecondName>"
        ),
        "migration class must reference each major's protocol type:\n{}",
        files[1].text
    );
    assert!(
        files[1]
            .text
            .contains("super(older.FirstName, newer.SecondName);"),
        "migration constructor must pass each major's protocol descriptor:\n{}",
        files[1].text
    );
    assert!(
        !files[1].text.contains("older.SecondName"),
        "migration must not reference the newer protocol name on the older module:\n{}",
        files[1].text
    );
}
