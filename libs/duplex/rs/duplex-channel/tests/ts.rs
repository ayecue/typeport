use duplex_protocol::Role;
use duplex_test_support::generation::DefinitionFixture;
use typeport_generator_core::ModuleName;

use crate::support::ts::TsFixture;

#[test]
fn should_generate_tracking() {
    let major = DefinitionFixture::load_major("tracking", 1);

    TsFixture::assert_protocol_modules("tracking", major);
}

#[test]
fn should_generate_flattened_text_and_lists_for_the_ts_tests() {
    let major = DefinitionFixture::load_major("explorer", 1);

    TsFixture::assert_protocol_modules("explorer", major);
}

#[test]
fn should_generate_the_calculator_modules_for_the_ts_tests() {
    let major = DefinitionFixture::load_major("calculator", 1);

    TsFixture::assert_protocol_modules("calculator", major);
}

#[test]
fn should_generate_the_calculator_2_and_its_migration_for_the_ts_tests() {
    TsFixture::assert_migration("calculator");
}

#[test]
fn should_generate_the_inventory_and_its_migration_for_the_ts_tests() {
    TsFixture::assert_files(
        "src/fixtures",
        &TsFixture::generate_protocol(
            ModuleName::new("inventory"),
            DefinitionFixture::load_major("inventory", 1),
            Role::Provider,
            &TsFixture::create_options(),
        ),
    );
    TsFixture::assert_migration("inventory");
}

#[test]
fn should_generate_the_login_modules_for_the_ts_tests() {
    let major = DefinitionFixture::load_major("login", 1);

    TsFixture::assert_protocol_modules("login", major);
}

#[test]
fn should_generate_the_vault_modules_for_the_ts_tests() {
    let major = DefinitionFixture::load_major("vault", 1);

    TsFixture::assert_protocol_modules("vault", major);
}

#[test]
fn should_generate_the_legacy_server_for_the_ts_tests() {
    let major = DefinitionFixture::load_major("legacy", 1);

    TsFixture::assert_files(
        "src/fixtures",
        &TsFixture::generate_protocol(
            ModuleName::new("legacy"),
            major,
            Role::Provider,
            &TsFixture::create_options(),
        ),
    );
}

#[test]
fn should_generate_the_layout_types_for_the_ts_tests() {
    TsFixture::assert_files("src/fixtures", &[TsFixture::generate_layouts()]);
}

#[test]
fn should_generate_the_measure_protocol_and_the_schema_it_imports_for_the_ts_tests() {
    let major = DefinitionFixture::load_major("measure", 1);

    TsFixture::assert_files("src/fixtures", &[TsFixture::generate_units()]);
    TsFixture::assert_files(
        "src/fixtures",
        &TsFixture::generate_protocol(
            ModuleName::new("measure"),
            major,
            Role::Provider,
            &TsFixture::create_options(),
        ),
    );
}

#[test]
fn should_generate_the_hooks_protocol_and_the_schema_it_aliases_for_the_ts_tests() {
    let major = DefinitionFixture::load_major("hooks", 1);

    TsFixture::assert_files("src/fixtures", &[TsFixture::generate_releases()]);
    TsFixture::assert_protocol_modules("hooks", major);
}

#[test]
fn should_generate_the_protocols_whose_names_shadow_locals_and_globals_for_the_ts_tests() {
    for (name, role, aliases) in [
        (
            "shadowing.codec",
            Role::Provider,
            ["reader", "writer", "value"],
        ),
        (
            "shadowing.handshake",
            Role::Client,
            ["open", "ack", "refusal"],
        ),
    ] {
        let history = TsFixture::create_shadowing_versions(aliases);
        let major = history.find_major(1).expect("major 1 exists");

        TsFixture::assert_files(
            "src/fixtures",
            &TsFixture::generate_protocol(
                ModuleName::new(name),
                major,
                role,
                &TsFixture::create_options(),
            ),
        );
    }
}

#[test]
fn should_generate_the_sensor_for_the_ts_tests() {
    let major = DefinitionFixture::load_major("tags", 1);

    TsFixture::assert_files(
        "src/fixtures",
        &TsFixture::generate_protocol(
            ModuleName::new("sensor"),
            major,
            Role::Provider,
            &TsFixture::create_options(),
        ),
    );
}

#[test]
fn should_generate_the_packages_own_definitions() {
    let (definition, codec) = TsFixture::generate_core();

    assert!(!definition.text.contains("@typeport/typecast-"));
    assert!(!definition.text.contains("BinaryReader"));
    assert!(!definition.text.contains("BinaryWriter"));
    TsFixture::create_package_folder("duplex-core", "src")
        .assert_up_to_date(&definition.path, &definition.text);
    TsFixture::create_package_folder("duplex-transport", "src/codec")
        .assert_up_to_date(&codec.path, &codec.text);
}
