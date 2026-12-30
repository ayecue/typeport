use std::path::Path;

use duplex_protocol::{Definition, Role};
use duplex_test_support::generation::{DefinitionFixture, OutputFolder};
use typedef_schema::{MinorVersionTable, Schema, SchemaLibrary, Version, VersionHistory};
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, ModuleName, OutputFile, ProtocolMigrationModule, ProtocolModule,
    SchemaModule,
};
use typeport_generator_ts::{TsGenerator, TsOptions};

pub struct TsFixture;

impl TsFixture {
    pub fn create_folder(folder: &str) -> OutputFolder {
        Self::create_package_folder("duplex-test-support", folder)
    }

    pub fn create_package_folder(package: &str, folder: &str) -> OutputFolder {
        OutputFolder::create_typescript(
            Path::new(env!("DUPLEX_TS")).join(package).join(folder),
            env!("CARGO_PKG_NAME"),
        )
    }

    pub fn create_options() -> TsOptions {
        TsOptions::default().with_suffix(".generated")
    }

    pub fn assert_files(folder: &str, files: &[OutputFile]) {
        let fixture = Self::create_folder(folder);

        for file in files {
            fixture.assert_up_to_date(&file.path, &file.text);
        }
    }

    pub fn generate_protocol(
        module: ModuleName,
        major: MinorVersionTable<'_, Definition>,
        role: Role,
        options: &TsOptions,
    ) -> Vec<OutputFile> {
        let source = format!("{} {}", module.name.as_str(), major.latest().version);
        let module = ProtocolModule::new(module, major, role, source);

        TsGenerator
            .generate_protocol(&module, options)
            .expect("the protocol generates")
    }

    pub fn assert_protocol_modules(name: &str, major: MinorVersionTable<'_, Definition>) {
        for role in [Role::Client, Role::Provider] {
            Self::assert_files(
                "src/fixtures",
                &Self::generate_protocol(
                    ModuleName::new(name),
                    major,
                    role,
                    &Self::create_options(),
                ),
            );
        }
    }

    pub fn assert_migration(name: &str) {
        let [older, newer] = [1, 2].map(|major| DefinitionFixture::load_major(name, major));
        let options = Self::create_options();
        let newer_module = ModuleName::new(name).with_major(2);
        let create_module = |module: ModuleName, major: MinorVersionTable<'static, Definition>| {
            ProtocolModule::new(
                module,
                major,
                Role::Provider,
                format!("{name} {}", major.latest().version),
            )
        };
        let migration = ProtocolMigrationModule {
            older: create_module(ModuleName::new(name), older),
            newer: create_module(newer_module.clone(), newer),
            source: format!(
                "{name} {} and {}",
                older.latest().version,
                newer.latest().version
            ),
            manual: false,
        };

        Self::assert_files(
            "src/fixtures",
            &Self::generate_protocol(newer_module, newer, Role::Provider, &options),
        );

        // `assert_protocol_modules` writes the provider module of major 1 in a parallel test.
        let older_file = format!("{name}.provider.generated.ts");
        let migration_files = TsGenerator
            .generate_protocol_migration(&migration, &options)
            .expect("the migration generates")
            .into_iter()
            .filter(|file| file.path != Path::new(&older_file))
            .collect::<Vec<_>>();

        assert_eq!(migration_files.len(), 1, "the migration module");
        Self::assert_files("src/fixtures", &migration_files);
    }

    pub fn generate_schema(folder: &Path, module: &str) -> OutputFile {
        let history = VersionHistory::<Schema>::load(folder).expect("the schema loads");
        let version = history.latest().expect("the schema has a version");
        let source = format!("{} {}", history.name(), version.version);
        let module = SchemaModule::new(
            ModuleName::new(module),
            &version.definition,
            &version.additions,
            source,
        )
        .with_codecs(CodecSet::new(["binary"]));

        TsGenerator
            .generate_schema(&module, &Self::create_options())
            .expect("the schema generates")
            .remove(0)
    }

    pub fn create_shadowing_versions(
        [units, layouts, releases]: [&str; 3],
    ) -> VersionHistory<Definition> {
        let source = format!(
            r#"
            use core 2.0;
            use units 1.0 as {units};
            use layouts 1.0 as {layouts};
            use releases as {releases};

            protocol Object = "shadowing" {{
                open {units}.Length;
                ack list<{layouts}.Signal>;
                refuse {releases}.ReleaseTag;

                provider Service {{
                    message Promise {{
                        length: {units}.Length,
                        signals: list<{layouts}.Signal>,
                        tag: {releases}.ReleaseTag?,
                        map: Map,
                        counts: record<string, u32>,
                    }} -> {releases}.Release
                    message Error {{
                        items: Stream<{units}.Length>(1..),
                    }} -> Stream<{layouts}.Shape>
                }}

                client Member {{
                    message M {{
                        shape: {layouts}.Shape,
                    }}
                }}
            }}

            struct Map {{
                units: record<{units}.Unit, {units}.Length>,
                data: Uint8Array,
            }}

            struct Uint8Array {{
                data: bytes(1..),
            }}

            enum RangeError {{
                First,
            }}

            struct Infinity {{
                error: RangeError,
            }}
            "#
        );
        let fixtures = DefinitionFixture::resolve_path("units")
            .parent()
            .expect("the fixtures folder")
            .to_owned();

        SchemaLibrary::new([fixtures])
            .build_versions("shadowing", &[(Version::new(1, 0), &source)])
            .expect("the shadowing protocol parses")
    }

    pub fn generate_units() -> OutputFile {
        Self::generate_schema(&DefinitionFixture::resolve_path("units"), "units")
    }

    pub fn generate_releases() -> OutputFile {
        Self::generate_schema(&DefinitionFixture::resolve_path("releases"), "releases")
    }

    pub fn generate_layouts() -> OutputFile {
        Self::generate_schema(&DefinitionFixture::resolve_path("layouts"), "layouts")
    }

    pub fn generate_core() -> (OutputFile, OutputFile) {
        let history = VersionHistory::<Schema>::load(&Path::new(env!("DUPLEX")).join("core"))
            .expect("the wire schema loads");
        let version = history.latest().expect("the wire schema has a version");
        let module = SchemaModule::new(
            ModuleName::new("definition"),
            &version.definition,
            &version.additions,
            format!("{} {}", history.name(), version.version),
        )
        .with_encoding_revision(version.encoding_revision);
        let options = Self::create_options();
        let definition = TsGenerator
            .generate_schema(&module, &options)
            .expect("the wire definition generates")
            .remove(0);
        let codec = TsGenerator
            .generate_binary_codec(&module, "@typeport/duplex-core/wire", &options)
            .expect("the wire codecs generate");

        (definition, codec)
    }
}
