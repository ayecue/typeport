use serde_json::Value as Json;
use typedef_schema_definition::{
    ConversionMode, FillSource, Literal, Rename, Rule, RuleSet, TypeRef, Version, VersionMigration,
};
use typedef_schema_history::{
    Entry, EntryKind, ItemMetadata, LiteralData, MajorData, MajorFooter, OrdinaryTag,
    OrdinaryTagDeclaration, VersionRecord,
};

pub const MODEL_BYTES: &[u8] = include_bytes!("../fixtures/model.data");
pub const MAJOR_BYTES: &[u8] = include_bytes!("../fixtures/major.data");
pub const LITERAL_BYTES: &[u8] = include_bytes!("../fixtures/literals.data");
pub const MODEL_SOURCE: &[u8] = b"struct Animal {}\r\n";

#[must_use]
pub fn model_data() -> MajorData {
    let mut model = VersionRecord::new(
        Version::new(1, 0),
        vec![
            Entry::new(EntryKind::STRUCT, "Animal", vec![Json::Null]),
            Entry::new(
                EntryKind::FIELD,
                "Animal.name",
                vec![Json::Null, Json::Null, Json::Null, Json::from(0)],
            ),
        ],
        None,
    );

    model.encoding_revision = 0;
    model.lock(None);

    let mut patch = VersionRecord::new(
        Version::new(1, 1),
        vec![Entry::new(
            EntryKind::FIELD,
            "Animal.retries",
            vec![
                Json::Null,
                Json::Null,
                LiteralData::encode(&Literal::Number("3".to_owned())),
                Json::from(1),
            ],
        )],
        Some(VersionMigration {
            up: RuleSet {
                rules: vec![Rule::Fill {
                    path: "Animal.retries".to_owned(),
                    source: FillSource::Constant(Literal::Number("3".to_owned())),
                }],
                ..RuleSet::default()
            },
            ..VersionMigration::default()
        }),
    );

    patch.encoding_revision = 0;

    MajorData {
        major: 1,
        files: vec![model, patch],
        footer: MajorFooter {
            ordinary_tag_declarations: vec![OrdinaryTagDeclaration {
                docs: vec!["A documentation hint.".to_owned()],
                name: "hint".to_owned(),
                ty: Some(TypeRef::Bool),
                places: vec!["struct".to_owned(), "message".to_owned()],
                repeatable: true,
            }],
            items: vec![ItemMetadata {
                path: "Animal".to_owned(),
                docs: vec!["An animal.".to_owned()],
                ordinary_tags: vec![
                    OrdinaryTag {
                        name: "hint".to_owned(),
                        value: Some(Literal::Text("shown".to_owned())),
                    },
                    OrdinaryTag {
                        name: "flag".to_owned(),
                        value: None,
                    },
                ],
            }],
            extension: status_bytes(),
            model_hash: MajorFooter::hash_model_source(MODEL_SOURCE),
        },
    }
}

#[must_use]
pub fn major_data() -> MajorData {
    let mut record = VersionRecord::new(
        Version::new(2, 0),
        vec![Entry::new(EntryKind::STRUCT, "NewAnimal", vec![Json::Null])],
        Some(VersionMigration {
            renames: vec![Rename {
                kind: EntryKind::STRUCT,
                path: "NewAnimal".to_owned(),
                previous_name: "Animal".to_owned(),
            }],
            up: RuleSet {
                mode: ConversionMode::Manual,
                rules: vec![
                    Rule::Fill {
                        path: "NewAnimal.owner".to_owned(),
                        source: FillSource::Copy("Animal.client".to_owned()),
                    },
                    Rule::Map {
                        path: "NewAnimal.Kind".to_owned(),
                        target: "NewAnimal.OtherKind".to_owned(),
                    },
                    Rule::Unavailable {
                        path: "NewAnimal.Obsolete".to_owned(),
                    },
                ],
            },
            down: RuleSet {
                mode: ConversionMode::Unavailable,
                rules: vec![Rule::Drop {
                    path: "Animal.weight".to_owned(),
                }],
            },
        }),
    );

    record.encoding_revision = 0;
    record.lock(None);

    MajorData {
        major: 2,
        files: vec![record],
        footer: MajorFooter::default(),
    }
}

#[must_use]
pub fn literal_data() -> MajorData {
    let literals = [
        Literal::Null,
        Literal::Bool(true),
        Literal::Number("-12.5".to_owned()),
        Literal::Text("hello\n".to_owned()),
        Literal::Name("Member".to_owned()),
        Literal::List(vec![Literal::Bool(false), Literal::Null]),
        Literal::Map(vec![(
            Literal::Name("answer".to_owned()),
            Literal::Number("42".to_owned()),
        )]),
    ];
    let entries = literals
        .iter()
        .enumerate()
        .map(|(index, literal)| {
            Entry::new(
                EntryKind::CONSTANT,
                format!("LITERAL_{index}"),
                vec![Json::Null, LiteralData::encode(literal)],
            )
        })
        .collect();
    let mut record = VersionRecord::new(Version::new(1, 0), entries, None);

    record.encoding_revision = 0;
    record.lock(None);

    MajorData {
        major: 1,
        files: vec![record],
        footer: MajorFooter::default(),
    }
}

#[must_use]
pub fn status_bytes() -> Vec<u8> {
    let mut bytes = vec![3, 1, 0, 0, 1, 1, 2, 7];

    bytes.extend_from_slice(b"use 2.0");
    bytes.extend_from_slice(&[2, 0, 1]);

    bytes
}

pub struct FixtureFile;

impl FixtureFile {
    pub fn write_golden(name: &str, data: &MajorData, golden: &[u8]) {
        let bytes = data.to_bytes();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);

        if std::env::var_os("UPDATE_GOLDEN").is_some() {
            std::fs::write(path, &bytes).expect("the golden update");
        } else {
            assert_eq!(
                bytes, golden,
                "history format changed; add format 5 with a converter: {name}"
            );
        }
    }

    pub fn read_golden(name: &str, bytes: &[u8]) -> MajorData {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);

        MajorData::parse(&file, bytes).expect("the format 4 golden")
    }
}
