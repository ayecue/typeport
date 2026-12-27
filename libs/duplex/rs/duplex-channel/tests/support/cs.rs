use std::path::Path;

use duplex_protocol::{Definition, Role};
use duplex_test_support::generation::{DefinitionFixture, OutputFolder};
use typedef_schema::{MinorVersionTable, Schema, VersionHistory};
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, ModuleName, OutputFile, ProtocolModule, SchemaModule,
};
use typeport_generator_cs::{CsGenerator, CsOptions};

pub struct CsFixture;

impl CsFixture {
    pub const TEST_SUPPORT: &str = "duplex-test-support/src/Generated";

    pub fn create_folder() -> OutputFolder {
        OutputFolder::create_csharp(Path::new(env!("DUPLEX_DOTNET")), env!("CARGO_PKG_NAME"))
    }

    pub fn assert_file(folder: &str, file: &OutputFile) {
        Self::create_folder().assert_up_to_date(Path::new(folder).join(&file.path), &file.text);
    }

    pub fn create_options() -> CsOptions {
        CsOptions::default().with_namespace("Typeport.Duplex.TestSupport.{Name}")
    }

    pub fn assert_roles(name: &str, fixture: &str) {
        let major = DefinitionFixture::load_major(fixture, 1);

        for role in [Role::Client, Role::Provider] {
            Self::assert_file(
                Self::TEST_SUPPORT,
                &Self::generate_protocol(name, major, role),
            );
        }
    }

    fn generate_protocol(
        name: &str,
        major: MinorVersionTable<'_, Definition>,
        role: Role,
    ) -> OutputFile {
        CsGenerator
            .generate_protocol(
                &ProtocolModule::new(
                    ModuleName::new(name),
                    major,
                    role,
                    format!("{name} {}", major.latest().version),
                ),
                &Self::create_options(),
            )
            .expect("the protocol generates")
            .remove(0)
    }

    pub fn generate_schema(folder: &Path, module: &str, options: &CsOptions) -> OutputFile {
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

        CsGenerator
            .generate_schema(&module, options)
            .expect("the schema generates")
            .remove(0)
    }

    pub fn generate_units() -> OutputFile {
        Self::generate_schema(
            &DefinitionFixture::resolve_path("units"),
            "units",
            &Self::create_options(),
        )
    }

    pub fn generate_releases() -> OutputFile {
        Self::generate_schema(
            &DefinitionFixture::resolve_path("releases"),
            "releases",
            &Self::create_options(),
        )
    }

    pub fn generate_layouts() -> OutputFile {
        Self::generate_schema(
            &DefinitionFixture::resolve_path("layouts"),
            "layouts",
            &Self::create_options(),
        )
    }

    pub fn generate_core() -> (OutputFile, OutputFile) {
        let history = VersionHistory::<Schema>::load(&Path::new(env!("DUPLEX")).join("core"))
            .expect("the wire schema loads");
        let version = history.latest().expect("the wire schema has a version");
        let module = SchemaModule::new(
            ModuleName::new("core"),
            &version.definition,
            &version.additions,
            format!("{} {}", history.name(), version.version),
        )
        .with_encoding_revision(version.encoding_revision);
        let options = CsOptions {
            namespace: "Typeport.Duplex".to_owned(),
            file: "Definition.g.cs".to_owned(),
            ..CsOptions::default()
        };

        CsGenerator
            .generate_definitions_and_codecs(&module, &options, "Codecs.g.cs")
            .expect("the wire definitions and codecs generate")
    }
}
