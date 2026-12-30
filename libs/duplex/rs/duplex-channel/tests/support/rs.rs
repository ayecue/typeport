use std::path::Path;

use duplex_protocol::{Definition, Role};
use duplex_test_support::generation::{DefinitionFixture, OutputFolder};
use typedef_schema::{MinorVersionTable, Schema, VersionHistory};
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, ModuleName, OutputFile, ProtocolMigrationModule, ProtocolModule,
    SchemaModule,
};
use typeport_generator_rs::{RsGenerator, RsOptions};

pub struct RsFixture;

impl RsFixture {
    pub fn generate_schema(folder: &Path, module: &str) -> OutputFile {
        let history = VersionHistory::<Schema>::load(folder).expect("the schema loads");
        let version = history.latest().expect("the schema has a version");
        let module = SchemaModule::new(
            ModuleName::new(module),
            &version.definition,
            &version.additions,
            format!("{} {}", history.name(), version.version),
        )
        .with_codecs(CodecSet::new(["binary"]))
        .with_encoding_revision(version.encoding_revision);

        RsGenerator
            .generate_schema(&module, &RsOptions::default())
            .expect("the schema generates")
            .remove(0)
    }

    pub fn generate_split_schema(
        folder: &Path,
        definition_module: &str,
        codec_module: &str,
        type_module: &str,
    ) -> (OutputFile, OutputFile) {
        let history = VersionHistory::<Schema>::load(folder).expect("the schema loads");
        let version = history.latest().expect("the schema has a version");
        let source = format!("{} {}", history.name(), version.version);
        let definition = SchemaModule::new(
            ModuleName::new(definition_module),
            &version.definition,
            &version.additions,
            source.clone(),
        )
        .with_encoding_revision(version.encoding_revision);
        let codec = SchemaModule::new(
            ModuleName::new(codec_module),
            &version.definition,
            &version.additions,
            source,
        )
        .with_encoding_revision(version.encoding_revision);
        let definition_file = RsGenerator
            .generate_schema(&definition, &RsOptions::default())
            .expect("the pure definition generates")
            .remove(0);
        let codec_file = RsGenerator
            .generate_binary_codec(&codec, type_module, &RsOptions::default())
            .expect("the binary codec generates");

        (definition_file, codec_file)
    }

    pub fn create_protocol_module<'a>(
        module: &str,
        folder: &str,
        major: MinorVersionTable<'a, Definition>,
        role: Role,
    ) -> ProtocolModule<'a> {
        let source = format!("{folder} {}", major.latest().version);

        ProtocolModule::new(ModuleName::new(module), major, role, source)
    }

    pub fn create_migration_module(name: &str) -> ProtocolMigrationModule<'static> {
        let [older, newer] = [1, 2].map(|major| DefinitionFixture::load_major(name, major));

        ProtocolMigrationModule {
            older: Self::create_protocol_module(name, name, older, Role::Provider),
            newer: Self::create_protocol_module(&format!("{name}_v2"), name, newer, Role::Provider),
            source: format!(
                "{name} {} and {}",
                older.latest().version,
                newer.latest().version
            ),
            manual: false,
        }
    }

    pub fn assert_migration(name: &str) {
        let files = RsGenerator
            .generate_protocol_migration(
                &Self::create_migration_module(name),
                &RsOptions::default(),
            )
            .expect("the migration generates");

        let [_, migration_file] = files.as_slice() else {
            panic!("the module of {name} 1 and the migration");
        };
        let module = format!("{name}_provider_migration");

        assert_eq!(
            migration_file.path,
            Path::new(&format!("{module}.rs")),
            "the migration module"
        );
        Self::assert_fixture(name, &module, &migration_file.text);
    }

    pub fn assert_fixture(folder: &str, module: &str, text: &str) {
        let stem = module
            .strip_prefix(folder)
            .and_then(|name| name.strip_prefix('_'))
            .unwrap_or(module);

        OutputFolder::create_rust_fixtures()
            .assert_up_to_date(format!("{folder}/{stem}.generated.rs"), text);
    }

    pub fn assert_protocol(module: &str, folder: &str, major: u16, role: Role) {
        let major = DefinitionFixture::load_major(folder, major);
        let file = RsGenerator
            .generate_protocol(
                &Self::create_protocol_module(module, folder, major, role),
                &RsOptions::default(),
            )
            .expect("the protocol generates")
            .remove(0);
        let stem = file
            .path
            .to_str()
            .and_then(|path| path.strip_suffix(".rs"))
            .expect("a Rust file");

        Self::assert_fixture(folder, stem, &file.text);
    }
}
