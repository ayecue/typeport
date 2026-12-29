use std::path::Path;

use duplex_protocol::Role;
use duplex_test_support::generation::DefinitionFixture;
use typeport_generator_core::{
    DefinitionGenerator, ModuleName, ProtocolMigrationModule, ProtocolModule,
};
use typeport_generator_cs::CsGenerator;

use crate::support::cs::CsFixture;

#[test]
fn should_generate_the_cs_wire_definitions_and_codecs() {
    let (definitions, codecs) = CsFixture::generate_core();

    assert!(!definitions.text.contains("Typecast.Binary"));
    assert!(!definitions.text.contains("class RoleCodec"));
    assert!(definitions.text.contains("class RoleMetadata"));
    assert!(
        codecs
            .text
            .contains("Typeport.Typecast.Binary.GeneratedCode")
    );
    assert!(!codecs.text.contains("Typeport.Typedef.Core.Tags"));

    CsFixture::assert_file("duplex-core/src", &definitions);
    CsFixture::assert_file("duplex-transport/src", &codecs);
}

#[test]
fn should_generate_tracking() {
    CsFixture::assert_roles("tracking", "tracking");
}

#[test]
fn should_generate_flattened_text_and_lists_for_the_cs_tests() {
    CsFixture::assert_roles("explorer", "explorer");
}

#[test]
fn should_generate_the_calculator_for_the_cs_tests() {
    CsFixture::assert_roles("calculator", "calculator");
}

#[test]
fn should_generate_the_calculator_2_and_its_migration_for_the_cs_tests() {
    let (older, newer) = (
        DefinitionFixture::load_major("calculator", 1),
        DefinitionFixture::load_major("calculator", 2),
    );
    let options = CsFixture::create_options();
    let newer_module = ModuleName::new("calculator").with_major(2);
    let migration = ProtocolMigrationModule {
        older: ProtocolModule::new(
            ModuleName::new("calculator"),
            older,
            Role::Provider,
            format!("calculator {}", older.latest().version),
        ),
        newer: ProtocolModule::new(
            newer_module.clone(),
            newer,
            Role::Provider,
            format!("calculator {}", newer.latest().version),
        ),
        source: format!(
            "calculator {} and {}",
            older.latest().version,
            newer.latest().version
        ),
        manual: false,
    };

    let newer_files = CsGenerator
        .generate_protocol(&migration.newer, &options)
        .expect("calculator 2 generates");

    for file in &newer_files {
        CsFixture::assert_file(CsFixture::TEST_SUPPORT, file);
    }

    let migration_files = CsGenerator
        .generate_protocol_migration(&migration, &options)
        .expect("calculator migration generates")
        .into_iter()
        .filter(|file| file.path != Path::new("Calculator.Provider.g.cs"))
        .collect::<Vec<_>>();

    assert_eq!(migration_files.len(), 1, "the migration module");
    CsFixture::assert_file(CsFixture::TEST_SUPPORT, &migration_files[0]);
}

#[test]
fn should_generate_the_measure_protocol_and_the_schema_it_imports_for_the_cs_tests() {
    CsFixture::assert_file(CsFixture::TEST_SUPPORT, &CsFixture::generate_units());
    CsFixture::assert_roles("measure", "measure");
}

#[test]
fn should_generate_the_hooks_protocol_and_the_schema_it_aliases_for_the_cs_tests() {
    CsFixture::assert_file(CsFixture::TEST_SUPPORT, &CsFixture::generate_releases());
    CsFixture::assert_roles("hooks", "hooks");
}

#[test]
fn should_generate_the_layouts_for_the_cs_tests() {
    CsFixture::assert_file(CsFixture::TEST_SUPPORT, &CsFixture::generate_layouts());
}

#[test]
fn should_generate_the_sensor_for_the_cs_tests() {
    CsFixture::assert_roles("sensor", "tags");
}

#[test]
fn should_generate_the_vault_for_the_cs_tests() {
    CsFixture::assert_roles("vault", "vault");
}

#[test]
fn should_generate_the_login_handshake_for_the_cs_tests() {
    CsFixture::assert_roles("login", "login");
}
