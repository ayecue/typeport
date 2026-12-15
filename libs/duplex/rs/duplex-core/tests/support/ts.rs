use std::path::Path;

use duplex_protocol::{Definition, Role};
use duplex_test_support::fixtures::resolve_definition_path;
use duplex_test_support::generation::OutputFolder;
use typedef_schema::{MinorVersionTable, Schema, VersionHistory};
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, ModuleName, OutputFile, ProtocolModule, SchemaModule,
};
use typeport_generator_ts::{DUPLEX_CORE, TsGenerator, TsOptions};

pub fn create_typescript_folder(folder: &str) -> OutputFolder {
    OutputFolder::create_typescript_package("duplex-core", folder)
}

pub fn create_options() -> TsOptions {
    TsOptions::default()
        .with_package(DUPLEX_CORE, "../src/index.js")
        .with_suffix(".generated")
}

pub fn assert_files(folder: &str, files: &[OutputFile]) {
    let fixture = create_typescript_folder(folder);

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
        assert_files(
            "test",
            &generate_protocol(ModuleName::new(name), major, role, &create_options()),
        );
    }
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
        .generate_schema(&module, &create_options())
        .expect("the schema generates")
        .remove(0)
}

pub fn generate_units() -> OutputFile {
    generate_schema(&resolve_definition_path("units"), "units")
}

pub fn generate_releases() -> OutputFile {
    generate_schema(&resolve_definition_path("releases"), "releases")
}

pub fn generate_layouts() -> OutputFile {
    generate_schema(&resolve_definition_path("layouts"), "layouts")
}

pub fn generate_core() -> OutputFile {
    generate_schema(&Path::new(env!("DUPLEX")).join("core"), "definition")
}
