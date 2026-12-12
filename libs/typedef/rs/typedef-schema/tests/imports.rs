use typedef_schema::{Literal, Schema, TypeKind, TypeOrigin, Version};

use crate::support::versions::{LEVEL, SchemaRoot, describe_error};

#[test]
fn should_declare_the_items_of_an_import_under_their_names() {
    let root = SchemaRoot::new("imports-flat", &[LEVEL]);
    let schema = Schema::parse_in(
        "use level 1.0;\nstruct S { limit: Limit, max: u32 = MAX }",
        &mut root.library(),
    )
    .expect("the import to resolve");

    let limit = schema
        .find_declaration("Limit")
        .expect("the imported `Limit`");
    let s = schema.find_declaration("S").expect("`S`");
    let TypeKind::Struct { fields, .. } = &s.kind else {
        panic!("a struct");
    };
    let TypeKind::Struct {
        fields: limit_fields,
        ..
    } = &limit.kind
    else {
        panic!("a struct");
    };

    assert_eq!(
        limit.origin,
        Some(TypeOrigin {
            schema: "level".to_owned(),
            version: Version::new(1, 0),
        })
    );
    assert_eq!(s.origin, None);
    assert_eq!(
        fields
            .iter()
            .chain(limit_fields)
            .map(|field| field.id.index())
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
}

#[test]
fn should_qualify_the_items_of_an_import_with_its_alias() {
    let root = SchemaRoot::new("imports-alias", &[LEVEL]);
    let schema = Schema::parse_in(
        "use level 1.0 as l;\nstruct Level { limit: l.Limit, max: u32 = l.MAX }",
        &mut root.library(),
    )
    .expect("the import to resolve");

    let limit = schema
        .find_declaration("l.Limit")
        .expect("the imported `l.Limit`");
    let TypeKind::Struct { fields, .. } = &limit.kind else {
        panic!("a struct");
    };

    assert!(schema.find_declaration("l.Level").is_some());
    assert_eq!(
        fields[0].ty,
        typedef_schema::TypeRef::Declaration("l.Level".to_owned())
    );
    assert_eq!(
        schema
            .find_constant("l.MAX")
            .map(|constant| constant.value.clone()),
        Some(Literal::Number("5".to_owned()))
    );
}

#[test]
fn should_read_a_snake_case_import_from_its_kebab_case_folder() {
    let root = SchemaRoot::new(
        "imports-kebab",
        &[("line-limits", "1.0", "struct Limit { max: u32 = 1 }")],
    );
    let schema = Schema::parse_in(
        "use line_limits 1.0;\nstruct S { limit: Limit }",
        &mut root.library(),
    )
    .expect("the import to resolve");

    assert_eq!(
        schema
            .find_declaration("Limit")
            .and_then(|limit| limit.origin.clone()),
        Some(TypeOrigin {
            schema: "line_limits".to_owned(),
            version: Version::new(1, 0),
        })
    );
}

#[test]
fn should_declare_a_schema_imported_through_two_imports_once() {
    let root = SchemaRoot::new(
        "imports-shared",
        &[
            LEVEL,
            (
                "alerts",
                "1.0",
                "use level 1.0;\nstruct Alert { level: Level }",
            ),
            ("logs", "1.0", "use level 1.0;\nstruct Log { level: Level }"),
        ],
    );
    let schema = Schema::parse_in("use alerts 1.0;\nuse logs 1.0;", &mut root.library())
        .expect("the imports to resolve");

    assert_eq!(
        schema
            .types()
            .iter()
            .filter(|declaration| declaration.name == "Level")
            .count(),
        1
    );
}

#[test]
fn should_reject_an_import_that_can_t_be_resolved_or_declares_a_declared_name() {
    let root = SchemaRoot::new("imports-invalid", &[LEVEL]);

    root.write_model("a", "use b;\nstruct A {}");
    root.write_model("b", "use a;\nstruct B {}");

    let sources = [
        "use level 1.0;\nenum Level { Other }",
        "use level 1.1;",
        "use unknown 1.0;",
        "use a 1.0;",
        "use level 1.0;\nuse level 1.0 as l;",
    ];

    let messages =
        sources.map(|source| describe_error(Schema::parse_in(source, &mut root.library())));

    assert_eq!(
        messages[..2],
        [
            "1:1: `use level 1.0;` declares `Level`, which is already declared; import it with `as`",
            "1:1: `level` has no version 1.1",
        ]
    );
    assert!(messages[2].starts_with("1:1: no schema folder `unknown` in `"));
    assert!(
        messages[3].contains("the history contains no versions"),
        "{}",
        messages[3]
    );
    assert_eq!(
        messages[4],
        "2:1: `level` is already imported; a file imports one version of a schema"
    );
}

#[test]
fn should_reject_a_minor_importing_another_major_or_an_older_minor() {
    let root = SchemaRoot::new(
        "imports-minors",
        &[
            LEVEL,
            (
                "level",
                "1.1",
                "enum Level { Warning, Error, Fatal }\nconst MAX: u32 = 5;\nstruct Limit { level: Level = Warning }",
            ),
            ("level", "2.0", "enum Level { Warning }"),
        ],
    );
    let releases = [
        ("use level 1.0;", "use level 1.1;"),
        ("use level 1.1;", "use level 2.0;"),
        ("use level 1.1;", "use level 1.0;"),
    ];

    let mut library = root.library();

    let messages = releases.map(|(older, newer)| {
        describe_error(library.build_versions::<Schema>(
            "settings",
            &[(Version::new(1, 0), older), (Version::new(1, 1), newer)],
        ))
    });

    assert_eq!(
        messages,
        [
            String::new(),
            "settings/1.1.schema:1:1: imports `level 2.0` where the previous minor imports 1.1; a minor may only import a newer minor of the same major; only a new major version (2.0) may do that".to_owned(),
            "settings/1.1.schema:1:1: imports `level 1.0` where the previous minor imports 1.1; a minor may only import a newer minor of the same major; only a new major version (2.0) may do that".to_owned(),
        ]
    );
}

#[test]
fn should_record_the_minor_of_an_imported_schema_each_minor_imports() {
    let root = SchemaRoot::new(
        "imports-minor-table",
        &[
            LEVEL,
            (
                "level",
                "1.1",
                "enum Level { Warning, Error, Fatal }\nconst MAX: u32 = 5;\nstruct Limit { level: Level = Warning }",
            ),
        ],
    );
    let mut library = root.library();

    let versions = library
        .build_versions::<Schema>(
            "settings",
            &[
                (
                    Version::new(1, 0),
                    "use level 1.0;\nstruct S { limit: Limit = {} }",
                ),
                (
                    Version::new(1, 1),
                    "use level 1.0;\nstruct S { limit: Limit = {} }",
                ),
                (
                    Version::new(1, 2),
                    "use level 1.1;\nstruct S { limit: Limit = {} }",
                ),
            ],
        )
        .expect("the versions to load");
    let latest = versions.latest().expect("a version");
    let origin = latest
        .definition
        .find_declaration("Limit")
        .and_then(|declaration| declaration.origin.clone())
        .expect("the imported `Limit`");
    let first = versions.versions().first().expect("the first version");

    assert_eq!(latest.additions.resolve_import_minors(&origin), [0, 0, 1]);
    assert_eq!(
        first.additions.resolve_import_minors(&TypeOrigin {
            schema: "level".to_owned(),
            version: Version::new(1, 0),
        }),
        [0]
    );
}

#[test]
fn should_import_the_version_a_requirement_selects() {
    let root = SchemaRoot::new(
        "imports-requirements",
        &[
            LEVEL,
            (
                "level",
                "1.1",
                "enum Level { Warning, Error, Fatal }\nconst MAX: u32 = 5;\nstruct Limit { level: Level = Warning }",
            ),
            ("level", "2.0", "enum Level { Warning }"),
        ],
    );
    let versions = ["use level;", "use level 1;", "use level 1.0;"].map(|source| {
        Schema::parse_in(source, &mut root.library())
            .expect("the import to resolve")
            .imports()[0]
            .version
    });

    assert_eq!(
        versions,
        [Version::new(2, 0), Version::new(1, 1), Version::new(1, 0)]
    );
}
