use std::path::PathBuf;

use duplex_protocol::{Definition, Plan};
use typedef_schema::{SchemaLibrary, TypeKind, Version, VersionHistory};
use typedef_test_support::HistoryRecorder;

use crate::support::imports::{CHECK, CHECKER, NOTE, POINT, POINT_1_1, SchemaRoot};

#[test]
fn should_import_a_schema_of_the_protocol_folder_name_from_another_root() {
    let schemas = SchemaRoot::new("protocol-import-folder-name", "doctor", &[("1.0", CHECK)]);
    let protocols = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("protocol-import-folders");
    let folder = protocols.join("doctor");
    let create_library = || SchemaLibrary::new([protocols.clone(), schemas.path.clone()]);

    let _ = std::fs::remove_dir_all(&protocols);

    HistoryRecorder::new(&mut create_library()).record::<Definition>(&folder, &[("1.0", CHECKER)]);

    let mut library = create_library();
    let versions = library.load::<Definition>(&folder);
    let error = SchemaLibrary::new([protocols.clone()])
        .load::<Definition>(&folder)
        .map(|_| ())
        .map_err(|error| error.to_string());

    let _ = std::fs::remove_dir_all(&protocols);

    assert_eq!(versions.expect("the versions").versions().len(), 1);
    assert_eq!(
        library.folders().collect::<Vec<_>>(),
        [schemas.path.join("doctor")]
    );
    assert_eq!(
        error,
        Err(format!(
            "the entry `imports` is invalid: no schema folder `doctor` in `{}`",
            protocols.display()
        ))
    );
}

#[test]
fn should_fingerprint_an_imported_type_like_a_declared_one() {
    let root = SchemaRoot::new("protocol-imports", "geometry", &[("1.0", POINT)]);
    let import_definition = Definition::parse_in(
        &format!("use core 1.0;\nuse geometry 1.0;\n{NOTE}"),
        &mut root.create_library(),
    )
    .expect("the import to resolve");
    let local_definition = Definition::parse(&format!("use core 1.0;\n{NOTE}\n{POINT}"))
        .expect("the local_definition types to parse");

    assert_eq!(
        import_definition.fingerprint(),
        local_definition.fingerprint()
    );
}

#[test]
fn should_fingerprint_an_imported_type_like_a_declared_one_with_the_same_minors() {
    let root = SchemaRoot::new(
        "protocol-import-additions",
        "geometry",
        &[("1.0", POINT), ("1.1", POINT_1_1)],
    );
    let mut library = root.create_library();

    let import_history = library
        .build_versions::<Definition>(
            "test",
            &[
                (
                    Version::new(1, 0),
                    &format!("use core 1.0;\nuse geometry 1.0;\n{NOTE}"),
                ),
                (
                    Version::new(1, 1),
                    &format!("use core 1.0;\nuse geometry 1.1;\n{NOTE}"),
                ),
            ],
        )
        .expect("a minor to import a newer minor of a schema");
    let local_history = VersionHistory::<Definition>::from_sources(
        "test",
        &[
            (
                Version::new(1, 0),
                &format!("use core 1.0;\n{NOTE}\n{POINT}"),
            ),
            (
                Version::new(1, 1),
                &format!("use core 1.0;\n{NOTE}\n{POINT_1_1}"),
            ),
        ],
    )
    .expect("the local_history types to parse");
    let latest = import_history.latest().expect("a latest version");
    let point = latest
        .definition
        .schema()
        .find_declaration("Point")
        .expect("the import_history `Point`");
    let TypeKind::Struct { fields, .. } = &point.kind else {
        panic!("a struct");
    };

    assert_eq!(
        fields
            .iter()
            .map(|field| latest.additions.types().resolve_field_minor(field))
            .collect::<Vec<_>>(),
        [0, 0, 1]
    );
    assert_eq!(
        import_history
            .versions()
            .iter()
            .map(|version| version.fingerprint)
            .collect::<Vec<_>>(),
        local_history
            .versions()
            .iter()
            .map(|version| version.fingerprint)
            .collect::<Vec<_>>()
    );
}

#[test]
fn should_lay_out_an_imported_type_by_the_minors_of_its_schema() {
    let root = SchemaRoot::new(
        "protocol-import-minors",
        "geometry",
        &[("1.0", POINT), ("1.1", POINT_1_1)],
    );
    let mut library = root.create_library();

    let import_history = library
        .build_versions::<Definition>(
            "test",
            &[(
                Version::new(1, 0),
                &format!("use core 1.0;\nuse geometry 1.1;\n{NOTE}"),
            )],
        )
        .expect("a first minor to import a second minor of a schema");
    let local_history = VersionHistory::<Definition>::from_sources(
        "test",
        &[(
            Version::new(1, 0),
            &format!("use core 1.0;\n{NOTE}\n{POINT_1_1}"),
        )],
    )
    .expect("the local_history types to parse");
    let version = import_history.latest().expect("a latest version");
    let point = version
        .definition
        .schema()
        .find_declaration("Point")
        .expect("the import_history `Point`");
    let TypeKind::Struct { fields, .. } = &point.kind else {
        panic!("a struct");
    };

    assert_eq!(
        fields
            .iter()
            .map(|field| version.additions.types().resolve_field_minor(field))
            .collect::<Vec<_>>(),
        [0, 0, 1]
    );
    assert_ne!(
        version.fingerprint,
        local_history
            .latest()
            .expect("a latest version")
            .fingerprint
    );
}

#[test]
fn should_reject_a_response_of_a_schema_imported_at_other_minors() {
    let root = SchemaRoot::new(
        "protocol-import-responses",
        "geometry",
        &[("1.0", POINT), ("1.1", POINT_1_1)],
    );
    let format_protocol = |response: &str| {
        format!(
            "use core 1.0;\nuse geometry 1.1;\nprotocol P = \"p\" {{ provider D {{ message Locate {{ point: Point }} -> {response} }} client C {{}} }}\nstruct Location {{ point: Point }}"
        )
    };
    let mut library = root.create_library();
    let messages = ["Point", "Location"].map(|response| {
        let versions = library
            .build_versions::<Definition>(
                "test",
                &[(Version::new(1, 0), &format_protocol(response))],
            )
            .expect("the protocol to parse");

        Plan::new(versions.find_major(1).expect("major 1"))
            .verify_import_minors()
            .map_err(|error| error.to_string())
    });

    assert_eq!(
        messages,
        [
            Err("the response of `Locate` uses types of `geometry`, which the protocol imports at a minor other than its own, but is encoded at the protocol's minor; declare it as a field of a struct of the protocol".to_owned()),
            Ok(()),
        ]
    );
}
