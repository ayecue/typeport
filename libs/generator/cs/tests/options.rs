use serde::Deserialize;
use serde::de::value::{Error, MapDeserializer, StrDeserializer, U64Deserializer};
use typeport_generator_core::{DefinitionGenerator, FolderName, ModuleName};
use typeport_generator_cs::{CsGenerator, CsOptions};

#[test]
fn should_default_namespace_and_file_templates() {
    let options = CsOptions::default();

    assert_eq!(
        options.create_namespace(&FolderName::new("ruler-marks")),
        "Generated"
    );
    assert_eq!(
        CsGenerator.name_file(&ModuleName::new("ruler-marks"), &options),
        "RulerMarks.g.cs"
    );
}

#[test]
fn should_fill_namespace_and_file_placeholders_including_major_and_snake() {
    let options = CsOptions::default().with_namespace("Acme.{Name}.{name}.{snake}");

    assert_eq!(
        options.create_namespace(&FolderName::new("ruler-marks")),
        "Acme.RulerMarks.ruler-marks.ruler_marks"
    );

    let module = ModuleName::new("ruler-marks");
    let custom = CsOptions {
        namespace: "Ns".to_owned(),
        file: "{Name}_{name}_{snake}_v{major}.g.cs".to_owned(),
        ..CsOptions::default()
    };

    assert_eq!(
        CsGenerator.name_file(&module, &custom),
        "RulerMarks_ruler-marks_ruler_marks_v.g.cs"
    );
    assert_eq!(
        CsGenerator.name_file(&ModuleName::new("ruler-marks").with_major(3), &custom),
        "RulerMarks_ruler-marks_ruler_marks_v3.g.cs"
    );
    assert_eq!(
        CsGenerator.name_file(&ModuleName::new("ruler-marks").with_major(0), &custom),
        "RulerMarks_ruler-marks_ruler_marks_v0.g.cs"
    );
}

#[test]
fn should_deserialize_options_with_serde_defaults_and_deny_unknown_fields() {
    let empty = MapDeserializer::<_, Error>::new(
        Vec::<(StrDeserializer<'_, Error>, StrDeserializer<'_, Error>)>::new().into_iter(),
    );
    let defaults = CsOptions::deserialize(empty).expect("empty map uses defaults");

    assert_eq!(defaults, CsOptions::default());

    let partial = MapDeserializer::new(
        vec![(
            StrDeserializer::<Error>::new("namespace"),
            StrDeserializer::<Error>::new("Corp.{Name}"),
        )]
        .into_iter(),
    );
    let partial_options = CsOptions::deserialize(partial).expect("partial map uses field defaults");

    assert_eq!(
        partial_options,
        CsOptions::default().with_namespace("Corp.{Name}")
    );

    let unknown = MapDeserializer::new(
        vec![(
            StrDeserializer::<Error>::new("namespace_prefix"),
            StrDeserializer::<Error>::new("X"),
        )]
        .into_iter(),
    );
    let unknown_error = CsOptions::deserialize(unknown).expect_err("unknown field is rejected");

    assert_eq!(
        unknown_error.to_string(),
        "unknown field `namespace_prefix`, expected one of `namespace`, `file`, `older_file`, `migration_file`, `protocol_file`, `older_protocol_file`, `protocol_migration_file`"
    );

    let wrong_type = MapDeserializer::new(
        vec![(
            StrDeserializer::<Error>::new("namespace"),
            U64Deserializer::<Error>::new(42),
        )]
        .into_iter(),
    );
    let type_error = CsOptions::deserialize(wrong_type).expect_err("numeric namespace fails");

    assert_eq!(
        type_error.to_string(),
        "invalid type: integer `42`, expected a string"
    );
}

#[test]
fn should_report_support_and_language_name() {
    let generator = CsGenerator;

    assert_eq!(DefinitionGenerator::name(&generator), "cs");

    let support = generator.describe_support();

    assert_eq!(support.codecs, ["binary", "json", "termbase"]);
    assert_eq!(
        support.roles,
        [
            typeport_generator_core::Role::Client,
            typeport_generator_core::Role::Provider
        ]
    );
    assert!(support.migrations);

    let files = generator
        .generate_target_files(&CsOptions::default())
        .expect("default target files succeed");

    assert_eq!(files, []);
}
