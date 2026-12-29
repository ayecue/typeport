use serde::Deserialize;
use serde::de::value::{Error, MapDeserializer, StrDeserializer};
use typeport_generator_core::{DefinitionGenerator, ModuleName};
use typeport_generator_ts::{DUPLEX_CORE, TsGenerator, TsOptions};

#[test]
fn should_resolve_packages_by_their_latest_mapping() {
    let options = TsOptions::default();

    assert_eq!(
        options.resolve_package(DUPLEX_CORE),
        "@typeport/duplex-core"
    );

    let mapped = options
        .with_package(DUPLEX_CORE, "@my-org/core")
        .with_package("custom-lib", "./vendor/custom-lib.js")
        .with_package(DUPLEX_CORE, "@my-org/core-v2");

    assert_eq!(mapped.resolve_package(DUPLEX_CORE), "@my-org/core-v2");
    assert_eq!(
        mapped.resolve_package("custom-lib"),
        "./vendor/custom-lib.js"
    );
    assert_eq!(
        mapped.resolve_package("unmapped-package"),
        "unmapped-package"
    );
}

#[test]
fn should_fill_file_templates_and_append_the_suffix_for_current_and_older_majors() {
    let default = TsOptions::default();

    assert_eq!(
        TsGenerator.name_file(&ModuleName::new("ruler-marks"), &default),
        "ruler-marks.ts"
    );
    assert_eq!(
        TsGenerator.name_file(&ModuleName::new("ruler-marks").with_major(2), &default),
        "ruler-marks.v2.ts"
    );
    assert_eq!(
        TsGenerator.name_file(&ModuleName::new("ruler-marks").with_major(0), &default),
        "ruler-marks.v0.ts"
    );

    let current = ModuleName::new("ruler-marks");
    let older = ModuleName::new("ruler-marks").with_major(4);
    let suffixed = TsOptions::default().with_suffix(".gen");

    assert_eq!(
        TsGenerator.name_file(&current, &suffixed),
        "ruler-marks.gen.ts"
    );
    assert_eq!(
        TsGenerator.name_file(&older, &suffixed),
        "ruler-marks.v4.gen.ts"
    );

    let custom_file = TsOptions {
        file: "{Name}_{name}_{snake}".to_owned(),
        older_file: "v{major}/{name}".to_owned(),
        extension: ".mjs".to_owned(),
        ..suffixed
    };

    assert_eq!(
        TsGenerator.name_file(&current, &custom_file),
        "RulerMarks_ruler-marks_ruler_marks.gen.ts"
    );
    assert_eq!(
        TsGenerator.name_file(&older, &custom_file),
        "v4/ruler-marks.gen.ts"
    );
}

#[test]
fn should_deserialize_partial_and_full_options_rejecting_unknown_fields() {
    let empty = MapDeserializer::<_, Error>::new(
        Vec::<(StrDeserializer<'_, Error>, StrDeserializer<'_, Error>)>::new().into_iter(),
    );

    assert_eq!(
        TsOptions::deserialize(empty).expect("defaults"),
        TsOptions::default()
    );

    let extension_only = MapDeserializer::new(
        [(
            StrDeserializer::<Error>::new("extension"),
            StrDeserializer::<Error>::new(""),
        )]
        .into_iter(),
    );
    let options = TsOptions::deserialize(extension_only).expect("extension-only options");

    assert_eq!(
        options,
        TsOptions {
            extension: String::new(),
            ..TsOptions::default()
        }
    );

    let unknown = MapDeserializer::new(
        [(
            StrDeserializer::<Error>::new("namespace"),
            StrDeserializer::<Error>::new("X"),
        )]
        .into_iter(),
    );
    let error = TsOptions::deserialize(unknown).expect_err("namespace is not a ts option");

    assert_eq!(
        error.to_string(),
        "unknown field `namespace`, expected one of `file`, `older_file`, `suffix`, `extension`, `packages`"
    );
}

#[test]
fn should_describe_support_without_termbase_and_with_migrations() {
    let support = TsGenerator.describe_support();

    assert_eq!(DefinitionGenerator::name(&TsGenerator), "ts");
    assert_eq!(support.codecs, ["binary", "json"]);
    assert_eq!(
        support.roles,
        [
            typeport_generator_core::Role::Client,
            typeport_generator_core::Role::Provider
        ]
    );
    assert!(support.migrations);
}
