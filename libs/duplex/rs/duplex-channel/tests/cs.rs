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
    CsFixture::assert_migration("calculator");
}

#[test]
fn should_generate_the_inventory_and_its_migration_for_the_cs_tests() {
    CsFixture::assert_roles("inventory", "inventory");
    CsFixture::assert_migration("inventory");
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
