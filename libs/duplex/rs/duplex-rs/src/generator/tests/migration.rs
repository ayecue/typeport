use duplex_protocol::MigrationPlanError;
use typedef_schema::Version;

use crate::generator::test_support::{FixtureSupport, PROTOCOL_SOURCES};
use crate::{BindingError, Generator};

#[test]
fn should_generate_provider_migration_modules_with_default_and_custom_runtime_paths() {
    let imports = FixtureSupport::empty_imports();
    let calculator = FixtureSupport::repository_fixture("calculator");
    let older = calculator.find_major(1).expect("major 1 exists");
    let newer = calculator.find_major(2).expect("major 2 exists");
    let older_path = FixtureSupport::path("super::calculator_v1_provider");
    let newer_path = FixtureSupport::path("super::calculator_v2_provider");

    let default_tokens = Generator::new(newer, &imports)
        .generate_migration(older, &older_path, &newer_path)
        .expect("default migration generates");

    FixtureSupport::assert_valid_rust(default_tokens.clone());

    let default_text = FixtureSupport::compact(&default_tokens);

    assert!(default_text.contains("duplex_provider::GENERATED_CODE_1_0"));
    assert!(default_text.contains("super::calculator_v1_provider"));
    assert!(default_text.contains("super::calculator_v2_provider"));

    let provider_path = FixtureSupport::path("custom_provider_runtime");
    let custom_tokens = Generator::new(newer, &imports)
        .with_provider(Some(&provider_path))
        .generate_migration(older, &older_path, &newer_path)
        .expect("custom provider migration generates");

    FixtureSupport::assert_valid_rust(custom_tokens.clone());

    let custom_text = FixtureSupport::compact(&custom_tokens);

    assert!(custom_text.contains("custom_provider_runtime::GENERATED_CODE_1_0"));
    assert!(!custom_text.contains("duplex_provider::GENERATED_CODE_1_0"));
}

#[test]
fn should_fail_migration_when_older_or_newer_side_has_no_protocol() {
    let imports = FixtureSupport::empty_imports();
    let schema_source = "use core 1.0;\nstruct Plain { id: u32 }";
    let older_plain_history =
        FixtureSupport::from_sources("older_plain", &[(Version::new(1, 0), schema_source)]);
    let newer_plain_history =
        FixtureSupport::from_sources("newer_plain", &[(Version::new(2, 0), schema_source)]);
    let older_proto_history =
        FixtureSupport::from_sources("older_proto", &[(Version::new(1, 0), PROTOCOL_SOURCES)]);
    let newer_proto_history =
        FixtureSupport::from_sources("newer_proto", &[(Version::new(2, 0), PROTOCOL_SOURCES)]);

    let older_plain = older_plain_history.find_major(1).unwrap();
    let newer_plain = newer_plain_history.find_major(2).unwrap();
    let older_proto = older_proto_history.find_major(1).unwrap();
    let newer_proto = newer_proto_history.find_major(2).unwrap();
    let older_path = FixtureSupport::path("super::older");
    let newer_path = FixtureSupport::path("super::newer");

    let older_missing = Generator::new(newer_proto, &imports)
        .generate_migration(older_plain, &older_path, &newer_path)
        .expect_err("older side without protocol fails");

    assert!(matches!(
        older_missing,
        BindingError::Migration(MigrationPlanError::NoProtocol)
    ));

    let newer_missing = Generator::new(newer_plain, &imports)
        .generate_migration(older_proto, &older_path, &newer_path)
        .expect_err("newer side without protocol fails");

    assert!(matches!(
        newer_missing,
        BindingError::Migration(MigrationPlanError::NoProtocol)
    ));
}
