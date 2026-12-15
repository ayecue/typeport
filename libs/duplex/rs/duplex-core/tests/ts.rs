use std::path::Path;

use duplex_protocol::Role;
use duplex_test_support::fixtures::resolve_definition_path;
use duplex_test_support::generation::load_major;
use typeport_generator_core::{
    DefinitionGenerator, ModuleName, ProtocolMigrationModule, ProtocolModule,
};
use typeport_generator_ts::TsGenerator;

use crate::support::ts::{
    assert_files, assert_protocol_modules, create_options, generate_core, generate_layouts,
    generate_protocol, generate_releases, generate_units,
};

#[test]
fn should_generate_the_calculator_modules_for_the_ts_tests() {
    let major = load_major(resolve_definition_path("calculator"), 1);

    assert_protocol_modules("calculator", major);
}

#[test]
fn should_generate_the_calculator_2_and_its_migration_for_the_ts_tests() {
    let (older, newer) = (
        load_major(resolve_definition_path("calculator"), 1),
        load_major(resolve_definition_path("calculator"), 2),
    );
    let options = create_options();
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
    };

    assert_files(
        "test",
        &generate_protocol(newer_module, newer, Role::Provider, &options),
    );

    // The migration also writes calculator 1's provider module, which the calculator test generates in parallel.
    let migration_files = TsGenerator
        .generate_protocol_migration(&migration, &options)
        .expect("the migration generates")
        .into_iter()
        .filter(|file| file.path != Path::new("calculator.provider.generated.ts"))
        .collect::<Vec<_>>();

    assert_eq!(migration_files.len(), 1, "the migration module");
    assert_files("test", &migration_files);
}

#[test]
fn should_generate_the_login_modules_for_the_ts_tests() {
    let major = load_major(resolve_definition_path("login"), 1);

    assert_protocol_modules("login", major);
}

#[test]
fn should_generate_the_vault_modules_for_the_ts_tests() {
    let major = load_major(resolve_definition_path("vault"), 1);

    assert_protocol_modules("vault", major);
}

#[test]
fn should_generate_the_legacy_server_for_the_ts_tests() {
    let major = load_major(resolve_definition_path("legacy"), 1);

    assert_files(
        "test",
        &generate_protocol(
            ModuleName::new("legacy"),
            major,
            Role::Provider,
            &create_options(),
        ),
    );
}

#[test]
fn should_generate_the_layout_types_for_the_ts_tests() {
    assert_files("test", &[generate_layouts()]);
}

#[test]
fn should_generate_the_measure_protocol_and_the_schema_it_imports_for_the_ts_tests() {
    let major = load_major(resolve_definition_path("measure"), 1);

    assert_files("test", &[generate_units()]);
    assert_files(
        "test",
        &generate_protocol(
            ModuleName::new("measure"),
            major,
            Role::Provider,
            &create_options(),
        ),
    );
}

#[test]
fn should_generate_the_hooks_protocol_and_the_schema_it_aliases_for_the_ts_tests() {
    let major = load_major(resolve_definition_path("hooks"), 1);

    assert_files("test", &[generate_releases()]);
    assert_protocol_modules("hooks", major);
}

#[test]
fn should_generate_the_sensor_for_the_ts_tests() {
    let major = load_major(resolve_definition_path("tags"), 1);

    assert_files(
        "test",
        &generate_protocol(
            ModuleName::new("sensor"),
            major,
            Role::Provider,
            &create_options(),
        ),
    );
}

#[test]
fn should_generate_the_packages_own_definitions() {
    assert_files("src", &[generate_core()]);
}
