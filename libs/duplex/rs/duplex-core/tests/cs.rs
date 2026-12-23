use duplex_test_support::fixtures::resolve_definition_path;
use duplex_test_support::generation::load_major;

use crate::support::cs::{
    assert_file, generate_core, generate_layouts, generate_protocol, generate_releases,
    generate_units,
};

const TEST_SUPPORT: &str = "duplex-test-support/src/Generated";

#[test]
fn should_generate_the_core_definition_for_the_cs_core() {
    assert_file("duplex-core/src", &generate_core());
}

#[test]
fn should_generate_the_calculator_for_the_cs_tests() {
    let major = load_major(resolve_definition_path("calculator"), 1);

    assert_file(TEST_SUPPORT, &generate_protocol("calculator", major));
}

#[test]
fn should_generate_the_measure_protocol_and_the_schema_it_imports_for_the_cs_tests() {
    let major = load_major(resolve_definition_path("measure"), 1);

    assert_file(TEST_SUPPORT, &generate_units());
    assert_file(TEST_SUPPORT, &generate_protocol("measure", major));
}

#[test]
fn should_generate_the_hooks_protocol_and_the_schema_it_aliases_for_the_cs_tests() {
    let major = load_major(resolve_definition_path("hooks"), 1);

    assert_file(TEST_SUPPORT, &generate_releases());
    assert_file(TEST_SUPPORT, &generate_protocol("hooks", major));
}

#[test]
fn should_generate_the_layouts_for_the_cs_tests() {
    assert_file(TEST_SUPPORT, &generate_layouts());
}

#[test]
fn should_generate_the_sensor_for_the_cs_tests() {
    let major = load_major(resolve_definition_path("tags"), 1);

    assert_file(TEST_SUPPORT, &generate_protocol("sensor", major));
}

#[test]
fn should_generate_the_vault_for_the_cs_tests() {
    let major = load_major(resolve_definition_path("vault"), 1);

    assert_file(TEST_SUPPORT, &generate_protocol("vault", major));
}
