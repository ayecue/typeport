use std::path::Path;

use duplex_protocol::{Definition, Role};
use duplex_test_support::fixtures::resolve_definition_path;
use duplex_test_support::generation::OutputFolder;
use typedef_schema::{MinorVersionTable, Schema, VersionHistory};
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, ModuleName, OutputFile, ProtocolModule, SchemaModule,
};
use typeport_generator_cs::{CsGenerator, CsOptions};

pub fn create_csharp_folder() -> OutputFolder {
    OutputFolder::create_csharp(Path::new(env!("DUPLEX_DOTNET")), "duplex-core")
}

pub fn assert_file(folder: &str, file: &OutputFile) {
    create_csharp_folder().assert_up_to_date(Path::new(folder).join(&file.path), &file.text);
}

pub fn create_options() -> CsOptions {
    CsOptions::default().with_namespace("Typeport.Duplex.TestSupport.{Name}")
}

pub fn generate_protocol(name: &str, major: MinorVersionTable<'_, Definition>) -> OutputFile {
    CsGenerator
        .generate_protocol(
            &ProtocolModule::new(
                ModuleName::new(name),
                major,
                Role::Provider,
                format!("{name} {}", major.latest().version),
            ),
            &create_options(),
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
    generate_schema(
        &resolve_definition_path("units"),
        "units",
        &create_options(),
    )
}

pub fn generate_releases() -> OutputFile {
    generate_schema(
        &resolve_definition_path("releases"),
        "releases",
        &create_options(),
    )
}

pub fn generate_layouts() -> OutputFile {
    generate_schema(
        &resolve_definition_path("layouts"),
        "layouts",
        &create_options(),
    )
}

pub fn generate_core() -> OutputFile {
    let options = CsOptions {
        namespace: "Typeport.Duplex".to_owned(),
        file: "Definition.g.cs".to_owned(),
        ..CsOptions::default()
    };

    generate_schema(&Path::new(env!("DUPLEX")).join("core"), "core", &options)
}
