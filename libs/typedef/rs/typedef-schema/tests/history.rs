use std::path::Path;

use typedef_schema::{
    AdditionTable, CommitAction, EntryKind, HISTORY_FOLDER, HistoryDefinition, HistoryFolder,
    MajorFooter, MigrationResponseTable, Schema, SchemaEntryReader, SchemaLibrary, TypeFingerprint,
    TypeKind, Value, Version, VersionHistory,
};

use crate::support::folders::find_schema_folders;
use crate::support::history::{
    ANIMAL_1_0, ANIMAL_1_1, ANIMAL_1_1_HEIGHT, ANIMAL_2_0, CONST_TAG_1_0, CONST_TAG_HINT,
    CONST_TAG_ID, DECIMAL_TAG_1_0, DECIMAL_TAG_PER, ModelFolder,
};

#[test]
fn should_preserve_utf8_histories_and_round_trip_utf16_le() {
    let parse = |encoding: &str| {
        Schema::parse(&format!(
            "struct Text {{ entries: record<string{encoding}, list<string?>> }}"
        ))
        .unwrap()
    };
    let default = parse("");
    let utf8 = parse("<utf8>");
    let utf16_le = parse("<utf16le>");
    let hash = |schema: &Schema| TypeFingerprint::hash_schema(schema, &AdditionTable::EMPTY);

    assert_eq!(default.to_entries(), utf8.to_entries());
    assert_eq!(hash(&default), hash(&utf8));
    assert_ne!(hash(&default), hash(&utf16_le));

    let loaded = SchemaEntryReader::new(&utf16_le.to_entries(), &utf16_le.to_footer())
        .read(&mut SchemaLibrary::default())
        .unwrap();

    assert_eq!(loaded.to_entries(), utf16_le.to_entries());
    assert_eq!(hash(&utf16_le), hash(&loaded));
    for encoding in ["utf16", "utf16be", "ascii", "", "utf8, utf16le"] {
        assert!(Schema::parse(&format!("struct Text {{ body: string<{encoding}> }}")).is_err());
    }
}

#[test]
fn should_read_every_schema_version_without_source() {
    let mut folders = Vec::new();

    find_schema_folders(
        &Path::new(env!("TYPEPORT_TESTS")).join("typedef/fixtures"),
        &mut folders,
    );

    let declarations = std::fs::read_to_string(
        Path::new(env!("TYPEPORT_TESTS")).join("typedef/fixtures/declarations.schema"),
    )
    .expect("the declarations fixture");
    let mut schemas = vec![(
        "declarations".to_owned(),
        Schema::parse(&declarations).expect("the declarations"),
    )];

    for folder in &folders {
        let mut library = SchemaLibrary::new([folder.parent().expect("a root").to_owned()]);
        let history = library.load::<Schema>(folder).expect("the folder to load");

        for version in history.versions() {
            schemas.push((
                format!("{} {}", folder.display(), version.version),
                version.definition.clone(),
            ));
        }
    }

    for (name, schema) in schemas {
        let entries = schema.to_entries();
        let roots: Vec<_> = folders
            .iter()
            .filter_map(|folder| folder.parent().map(Path::to_owned))
            .collect();
        let direct = SchemaEntryReader::new(&entries, &MajorFooter::default())
            .read(&mut SchemaLibrary::new(roots))
            .unwrap_or_else(|error| panic!("{name}: direct read: {error}"));

        assert_eq!(direct.to_entries(), entries, "{name}: direct entries");
        assert_eq!(
            TypeFingerprint::hash_schema(&direct, &AdditionTable::EMPTY),
            TypeFingerprint::hash_schema(&schema, &AdditionTable::EMPTY),
            "{name}: direct fingerprint"
        );
    }
}

#[test]
fn should_preserve_declaration_order_in_the_footer() {
    let schema = Schema::parse("struct B {}\nstruct A {}").expect("the schema");
    let entries = schema.to_entries();
    let footer = schema.to_footer();

    assert_eq!(footer.items[0].path, "B");
    assert_eq!(footer.items[1].path, "A");

    let direct = SchemaEntryReader::new(&entries, &footer)
        .read(&mut SchemaLibrary::default())
        .expect("the direct schema");

    assert_eq!(direct.types()[0].name, "B");
    assert_eq!(direct.types()[1].name, "A");
    assert_eq!(direct.to_footer(), footer);
}

#[test]
fn should_refresh_ordinary_tags_without_changing_a_lock() {
    let folder = ModelFolder::new("footer-refresh", CONST_TAG_1_0);
    let mut animal = folder.load();

    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to commit");
    animal.lock().expect("1.0 to lock");

    let lock = animal.history().newest_release().expect("1.0").lock;
    let source = CONST_TAG_HINT.replace(
        "@id(1) @hint(\"a\") struct A {}",
        "/// A documented type.\n@id(1) @hint(\"a\") struct A {}",
    );

    folder.write_model(&source);

    let mut animal = folder.load();

    assert_eq!(animal.plan_commit(), CommitAction::NoChange);
    assert!(animal.footer_is_stale());
    assert_eq!(
        animal
            .commit(&MigrationResponseTable::default())
            .expect("the footer to refresh"),
        CommitAction::NoChange
    );
    assert!(!animal.footer_is_stale());
    assert_eq!(animal.history().newest_release().expect("1.0").lock, lock);

    let item = animal
        .history()
        .footer(1)
        .and_then(|footer| footer.items.iter().find(|item| item.path == "A"))
        .expect("the type metadata");

    assert_eq!(item.docs, ["A documented type."]);
    assert_eq!(item.ordinary_tags.len(), 1);
    assert_eq!(item.ordinary_tags[0].name, "hint");
}

#[test]
fn should_load_format_4_versions_and_reject_an_uncommitted_model_edit() {
    let folder = ModelFolder::new("data-only", ANIMAL_1_0);
    let mut animal = folder.load();

    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to commit");
    animal.lock().expect("1.0 to lock");
    folder.write_model(ANIMAL_1_1_HEIGHT);

    let mut animal = folder.load();

    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.1 to remain open");

    let history = VersionHistory::<Schema>::load(&folder.path).expect("data-only loading");

    assert_eq!(history.versions().len(), 2);
    assert_eq!(history.latest().expect("1.1").version, Version::new(1, 1));
    assert_eq!(history.latest().expect("1.1").encoding_revision, 1);

    folder.write_model("this is not a schema");

    let error = VersionHistory::<Schema>::load(&folder.path).expect_err("the model guard");

    assert!(error.to_string().contains("typeport commit"));
}

#[test]
fn should_create_a_patch_for_a_minor_and_a_model_for_a_major() {
    let folder = ModelFolder::new("animal", ANIMAL_1_0);
    let mut animal = folder.load();

    assert_eq!(
        animal.plan_commit(),
        CommitAction::Create(Version::new(1, 0))
    );
    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to be written");
    assert_eq!(animal.lock().expect("1.0 to lock"), Version::new(1, 0));

    folder.write_model(ANIMAL_1_1);

    let mut animal = folder.load();
    let draft = animal.draft().expect("a draft minor").clone();

    assert_eq!(draft.version, Version::new(1, 1));
    assert_eq!(draft.reason, None);
    assert_eq!(
        draft
            .entries
            .iter()
            .map(|entry| (entry.kind, entry.path.as_str()))
            .collect::<Vec<_>>(),
        [(EntryKind::FIELD, "Animal.weight")]
    );
    assert_eq!(
        animal.plan_commit(),
        CommitAction::Create(Version::new(1, 1))
    );
    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.1 to be written");

    folder.write_model(ANIMAL_1_1_HEIGHT);

    let mut animal = folder.load();

    assert_eq!(
        animal.plan_commit(),
        CommitAction::Update(Version::new(1, 1))
    );
    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.1 to be rewritten");

    let versions = animal
        .resolve_versions(&mut SchemaLibrary::default())
        .expect("the versions");
    let latest = versions.latest().expect("1.1");
    let TypeKind::Struct { fields, .. } = &latest.definition.types()[0].kind else {
        panic!("a struct");
    };

    assert_eq!(latest.version, Version::new(1, 1));
    assert_eq!(
        fields
            .iter()
            .map(|field| latest.additions.resolve_field_minor(field))
            .collect::<Vec<_>>(),
        [0, 0, 1, 1]
    );

    folder.write_model(ANIMAL_2_0);

    let animal = folder.load();
    let draft = animal.draft().expect("a draft major");

    assert_eq!(draft.version, Version::new(2, 0));
    assert_eq!(draft.reason.as_deref(), Some("removes `Animal.age`"));
    assert_eq!(
        animal.plan_commit(),
        CommitAction::Replace {
            open: Version::new(1, 1),
            version: Version::new(2, 0),
        }
    );
}

#[test]
fn should_fail_to_resolve_the_versions_of_a_model_with_uncommitted_changes() {
    let folder = ModelFolder::new("uncommitted", ANIMAL_1_0);
    let mut animal = folder.load();

    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to be written");
    animal.lock().expect("1.0 to lock");
    folder.write_model(ANIMAL_1_1);

    let error = folder
        .load()
        .resolve_versions(&mut SchemaLibrary::default())
        .expect_err("1.1 isn't committed");

    assert!(
        error.to_string().ends_with(&format!(
            "model.schema: the model describes the new minor 1.1; run `typeport commit {}` to record it",
            folder.path.display()
        )),
        "{error}"
    );
}

#[test]
fn should_reject_a_locked_version_whose_entries_changed() {
    let folder = ModelFolder::new("tampered", ANIMAL_1_0);
    let mut animal = folder.load();

    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to be written");
    animal.lock().expect("1.0 to lock");

    let file = folder.path.join(HISTORY_FOLDER).join("1.data");
    let mut bytes = std::fs::read(&file).expect("1.data");
    let start = bytes
        .windows(b"Animal.age".len())
        .position(|window| window == b"Animal.age")
        .expect("the field's path");

    bytes[start..start + b"Animal.age".len()].copy_from_slice(b"Animal.ago");
    std::fs::write(&file, bytes).expect("the edit");

    let error = HistoryFolder::load(&folder.path).expect_err("the hash to fail");

    assert!(
        error.to_string().ends_with(
            "1.0 is locked, but its entries don't match its hash; a locked version can't change"
        ),
        "{error}"
    );
}

#[test]
fn should_require_a_major_for_a_changed_versioned_tag() {
    let folder = ModelFolder::new("tagged", CONST_TAG_1_0);
    let mut history = folder.load();

    history
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to be written");
    history.lock().expect("1.0 to lock");
    folder.write_model(CONST_TAG_HINT);
    assert_eq!(folder.load().plan_commit(), CommitAction::NoChange);
    folder.write_model(CONST_TAG_ID);

    let history = folder.load();
    let draft = history.draft().expect("a draft major");

    assert_eq!(draft.version, Version::new(2, 0));
    assert_eq!(
        draft.reason.as_deref(),
        Some("changes the versioned tag `@id` of `A`")
    );
}

#[test]
fn should_read_a_struct_tag_value_from_the_history_and_require_a_major_when_it_changes() {
    let folder = ModelFolder::new("decimal", DECIMAL_TAG_1_0);
    let mut history = folder.load();

    history
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to be written");
    history.lock().expect("1.0 to lock");

    let versions = VersionHistory::<Schema>::load(&folder.path).expect("data-only loading");
    let schema = &versions.latest().expect("1.0").definition;
    let declaration = schema.find_declaration("A").expect("A");
    let values: Vec<Option<Value>> = schema
        .resolve_struct_fields(declaration)
        .iter()
        .map(|field| schema.resolve_tag_value(&field.tags.tags()[0]))
        .collect();

    assert_eq!(
        values,
        [
            Some(Value::Struct(vec![
                ("units".to_owned(), Value::Integer(256)),
                ("per".to_owned(), Value::Integer(360)),
            ])),
            Some(Value::Struct(vec![
                ("units".to_owned(), Value::Integer(256)),
                ("per".to_owned(), Value::Integer(1)),
            ])),
        ]
    );
    assert_eq!(
        schema.to_entries(),
        Schema::parse(DECIMAL_TAG_1_0)
            .expect("the model")
            .to_entries()
    );

    folder.write_model(DECIMAL_TAG_PER);

    let history = folder.load();
    let draft = history.draft().expect("a draft major");

    assert_eq!(draft.version, Version::new(2, 0));
}

#[test]
fn should_list_each_version_of_a_major_in_its_notes() {
    let folder = ModelFolder::new("noted", ANIMAL_1_0);
    let mut animal = folder.load();

    animal
        .commit(&MigrationResponseTable::default())
        .expect("1.0 to be written");
    animal.lock().expect("1.0 to lock");
    folder.write_model(ANIMAL_1_1_HEIGHT);
    folder
        .load()
        .commit(&MigrationResponseTable::default())
        .expect("1.1 to be written");

    let notes =
        std::fs::read_to_string(folder.path.join(HISTORY_FOLDER).join("1.notes")).expect("1.notes");

    assert_eq!(
        notes,
        "# 1.0\n\n+ struct Animal\n\n# 1.1 (open)\n\n+ field Animal.weight\n+ field Animal.height\n"
    );
}

#[test]
fn should_reject_unions_with_more_than_256_variants() {
    let variants: Vec<String> = (0..256).map(|index| format!("V{index}")).collect();
    let ok = format!("union Max {{ {} }}", variants.join(", "));

    assert!(Schema::parse(&ok).is_ok());

    let mut too_many = variants;

    too_many.push("V256".to_owned());

    let err = Schema::parse(&format!("union TooMany {{ {} }}", too_many.join(", ")))
        .expect_err("257 variants must fail");

    assert!(
        err.message.contains("at most 256 are supported"),
        "{}",
        err.message
    );
}

#[test]
fn should_treat_wire_affecting_requirements_as_breaking_and_fingerprinted() {
    let base = Schema::parse("struct S { n: u32(10..=99), raw: bytes(32..=32) }").unwrap();
    let widened = Schema::parse("struct S { n: u32(10..=100), raw: bytes(32..=32) }").unwrap();
    let unbounded = Schema::parse("struct S { n: u32(10..=99), raw: bytes(..=64) }").unwrap();

    assert_ne!(
        TypeFingerprint::hash_schema(&base, &AdditionTable::EMPTY),
        TypeFingerprint::hash_schema(&widened, &AdditionTable::EMPTY),
    );
    assert_ne!(
        TypeFingerprint::hash_schema(&base, &AdditionTable::EMPTY),
        TypeFingerprint::hash_schema(&unbounded, &AdditionTable::EMPTY),
    );
    assert_ne!(
        TypeFingerprint::hash_schema_at_revision(&base, &AdditionTable::EMPTY, 0),
        TypeFingerprint::hash_schema_at_revision(&base, &AdditionTable::EMPTY, 1),
    );

    let err = VersionHistory::<Schema>::from_sources(
        "req",
        &[
            (Version::new(1, 0), "struct S { n: u32(10..=99) }"),
            (Version::new(1, 1), "struct S { n: u32(10..=100) }"),
        ],
    )
    .expect_err("changing integer range must require a major");

    assert!(err.to_string().contains("range requirement"), "{err}");

    let empty_migration = typedef_schema::VersionMigration::default();
    let migration =
        typedef_schema::TypeMigration::new(&base, &widened, &empty_migration).expect("migration");

    assert!(!migration.is_identical(
        &typedef_schema::TypeShape::Struct("S"),
        &typedef_schema::TypeShape::Struct("S"),
    ));
}
