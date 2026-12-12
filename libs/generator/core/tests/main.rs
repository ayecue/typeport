use std::path::{Path, PathBuf};

use serde::Deserialize;
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, FileState, FolderName, GenerationConfig, GenerationError,
    GeneratorRegistry, ModuleName, OutputFile, ProtocolMigrationModule, ProtocolModule, Role,
    SchemaMigrationModule, SchemaModule, Support, Target,
};

struct TestGenerator;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TestGeneratorOptions {
    #[serde(default)]
    prefix: String,
}

impl TestGenerator {
    fn describe(module: &ModuleName) -> String {
        match module.major {
            Some(major) => format!("{}@{major}", module.name.as_str()),
            None => module.name.as_str().to_owned(),
        }
    }
}

impl DefinitionGenerator for TestGenerator {
    type Options = TestGeneratorOptions;

    fn name(&self) -> &'static str {
        "listing"
    }

    fn describe_support(&self) -> Support {
        Support {
            codecs: vec!["binary"],
            roles: vec![Role::Client],
            migrations: true,
        }
    }

    fn name_file(&self, module: &ModuleName, options: &TestGeneratorOptions) -> String {
        format!("{}{}.txt", options.prefix, Self::describe(module))
    }

    fn generate_schema(
        &self,
        module: &SchemaModule<'_>,
        options: &TestGeneratorOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let imports: Vec<&str> = module.imports.iter().map(FolderName::as_str).collect();

        Ok(vec![OutputFile::new(
            self.name_file(&module.module, options),
            format!(
                "schema {} minor={} codecs={:?} imports={imports:?} revision={:?}",
                module.source,
                module.minor,
                module.codecs.iter().collect::<Vec<_>>(),
                module.encoding_revision
            ),
        )])
    }

    fn generate_protocol(
        &self,
        module: &ProtocolModule<'_>,
        options: &TestGeneratorOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(vec![OutputFile::new(
            self.name_file(&module.module, options),
            format!("protocol {}", module.describe()),
        )])
    }

    fn generate_schema_migration(
        &self,
        migration: &SchemaMigrationModule<'_>,
        _options: &TestGeneratorOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(vec![OutputFile::new(
            format!("{}.migration.txt", Self::describe(&migration.older.module)),
            format!(
                "{} -> {} ({})",
                Self::describe(&migration.older.module),
                Self::describe(&migration.newer.module),
                migration.source
            ),
        )])
    }

    fn generate_protocol_migration(
        &self,
        migration: &ProtocolMigrationModule<'_>,
        options: &TestGeneratorOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(vec![OutputFile::new(
            format!(
                "{}.migration.txt",
                self.name_file(&migration.older.module, options)
            ),
            migration.source.clone(),
        )])
    }
}

fn create_registry() -> GeneratorRegistry {
    GeneratorRegistry::default().with_language(TestGenerator)
}

fn find_fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(path)
}

fn generate(target: &Target) -> Vec<(String, String)> {
    create_registry()
        .generate(target)
        .expect("the target generates")
        .into_iter()
        .map(|file| (file.display_path(&target.output), file.text))
        .collect()
}

#[test]
fn should_read_the_targets_of_typeport_toml_relative_to_the_file() {
    let targets = GenerationConfig::parse(
        r#"
        roots = ["schemas"]

        [[target]]
        language = "listing"
        folders = ["schemas/gauge"]
        output = "generated"
        codecs = ["binary"]
        role = "client"
        migrations = true

        [target.options]
        prefix = "x-"
        "#,
        Path::new("/project"),
    )
    .expect("the configuration parses");
    let target = &targets[0];

    assert_eq!(
        (
            target.language.as_str(),
            target.folders.clone(),
            target.roots.clone(),
            target.output.clone(),
        ),
        (
            "listing",
            vec![PathBuf::from("/project/schemas/gauge")],
            vec![PathBuf::from("/project/schemas")],
            PathBuf::from("/project/generated"),
        )
    );
    assert_eq!(
        (target.codecs.clone(), target.role, target.migrations),
        (CodecSet::new(["binary"]), Some(Role::Client), true)
    );
    assert_eq!(target.options["prefix"].as_str(), Some("x-"));
}

#[test]
fn should_reject_unknown_fields_and_codecs_listed_twice() {
    let unknown = GenerationConfig::parse(
        "[[target]]\nlanguage = \"listing\"\nfolders = []\noutput = \".\"\nnamespace = \"A\"\n",
        Path::new("."),
    );
    let twice = GenerationConfig::parse(
        "[[target]]\nlanguage = \"listing\"\nfolders = []\noutput = \".\"\ncodecs = [\"json\", \"json\"]\n",
        Path::new("."),
    );

    assert!(unknown.unwrap_err().contains("unknown field `namespace`"));
    assert_eq!(twice.unwrap_err(), "the codec `json` is listed twice");
}

#[test]
fn should_name_the_registered_languages_for_an_unknown_language() {
    let target = Target::new("go", Vec::new(), PathBuf::from("."));
    let error = create_registry().generate(&target).unwrap_err();

    assert_eq!(
        error.to_string(),
        "unknown language `go`; the languages are `listing`"
    );
}

#[test]
fn should_reject_what_the_language_doesnt_support() {
    let mut target = Target::new("listing", Vec::new(), PathBuf::from("."));

    target.codecs = CodecSet::new(["json"]);

    let codec = create_registry().generate(&target).unwrap_err();

    target.codecs = CodecSet::default();
    target.role = Some(Role::Provider);

    let role = create_registry().generate(&target).unwrap_err();

    assert_eq!(
        codec.to_string(),
        "the `listing` generator has no `json` codec; its codecs are `binary`"
    );
    assert_eq!(
        role.to_string(),
        "the `listing` generator doesn't write the `provider` role; its roles are `client`"
    );
}

#[test]
fn should_reject_options_the_language_doesnt_know() {
    let mut target = Target::new("listing", Vec::new(), PathBuf::from("."));

    target
        .insert_option("namespace=\"A\"")
        .expect("the option is set");

    let error = create_registry().generate(&target).unwrap_err();

    assert!(
        error
            .to_string()
            .starts_with("the options of the `listing` target: unknown field `namespace`"),
        "{error}"
    );
}

#[test]
fn should_set_options_from_assignments_as_toml_values_or_strings() {
    let mut target = Target::new("listing", Vec::new(), PathBuf::from("."));

    for assignment in ["prefix=x-", "count=3", "packages.\"@a/b\"=\"./b.js\""] {
        target.insert_option(assignment).expect("the option is set");
    }

    assert_eq!(
        target.options.to_string(),
        "count = 3\nprefix = \"x-\"\n\n[packages]\n\"@a/b\" = \"./b.js\"\n"
    );
}

#[test]
fn should_pass_a_schema_folder_with_its_imports_and_codecs() {
    let mut target = Target::new(
        "listing",
        vec![find_fixture("libs/typedef/fixtures/gauge")],
        PathBuf::from("out"),
    );

    target.codecs = CodecSet::new(["binary"]);
    target
        .insert_option("prefix=x-")
        .expect("the option is set");

    assert_eq!(
        generate(&target),
        [(
            "x-gauge.txt".to_owned(),
            "schema gauge 1.1 minor=1 codecs=[\"binary\"] imports=[\"ruler\"] revision=Some(0)"
                .to_owned()
        )]
    );
}

#[test]
fn should_pair_each_older_major_with_the_next_for_migrations() {
    let mut target = Target::new(
        "listing",
        vec![
            find_fixture("libs/typedef/fixtures/migration"),
            find_fixture("libs/duplex/fixtures/calculator"),
        ],
        PathBuf::from("out"),
    );

    target.migrations = true;
    target.role = Some(Role::Client);

    let files = generate(&target);
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();

    assert_eq!(
        names,
        [
            "migration.txt",
            "migration@1.migration.txt",
            "calculator.txt",
            "calculator@1.txt.migration.txt"
        ]
    );
    assert_eq!(
        files[1].1,
        "migration@1 -> migration (migration 1.0 and 2.0)"
    );
    assert_eq!(files[2].1, "protocol calculator 2.0 for the client (user)");
}

#[test]
fn should_generate_an_older_major_when_the_target_selects_it() {
    let mut target = Target::new(
        "listing",
        vec![find_fixture("libs/duplex/fixtures/calculator")],
        PathBuf::from("out"),
    );

    target.major = Some(1);
    target.role = Some(Role::Client);

    assert_eq!(
        generate(&target),
        [(
            "calculator.txt".to_owned(),
            "protocol calculator 1.1 for the client (user)".to_owned()
        )]
    );

    target.major = Some(3);

    assert!(
        create_registry()
            .generate(&target)
            .unwrap_err()
            .to_string()
            .ends_with("the history has no versions of 3.x")
    );
}

#[test]
fn should_refuse_a_protocol_target_without_a_role() {
    let target = Target::new(
        "listing",
        vec![find_fixture("libs/duplex/fixtures/calculator")],
        PathBuf::from("out"),
    );

    let error = create_registry().generate(&target).unwrap_err().to_string();

    assert!(
        error.ends_with(
            "a protocol's module serves one role; set `role = \"client\"` or `role = \"provider\"`"
        ),
        "{error}"
    );
}

#[test]
fn should_write_only_files_whose_text_changed() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("typeport-generator-core/files");
    let _ = std::fs::remove_dir_all(&folder);
    let file = OutputFile::new("a.txt", "a\n").with_folder(&folder);

    assert_eq!(file.compare(), FileState::Missing);
    assert!(file.write().expect("the file is written"));
    assert!(!file.write().expect("the file is current"));

    std::fs::write(&file.path, "a\r\n").expect("the CRLF checkout");

    assert_eq!(file.compare(), FileState::Current);

    std::fs::write(&file.path, "b\n").expect("the edit");

    assert_eq!(file.compare(), FileState::Stale);
}
