use std::path::{Path, PathBuf};

use duplex_test_support::generated::GeneratedFolder;
use typedef_schema::Schema;
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, GeneratorRegistry, ModuleName, Role, SchemaModule, Target,
};
use typeport_generator_greyscript::{GreyScriptGenerator, GreyScriptOptions, VariantSet};

const DRAWING: &str = "const tag drawing on variant;

union Command {
    Clear,
    @drawing Line { x: i32, y: i32 },
    Commit,
    @drawing Fill { color: u32 },
}
";

fn find_fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(path)
}

fn create_target(folder: &str) -> Target {
    let mut target = Target::new(
        "greyscript",
        vec![find_fixture(folder)],
        PathBuf::from("out"),
    );

    target.codecs = CodecSet::new(["termbase"]);

    target
}

fn generate(target: &Target) -> Result<Vec<(String, String)>, String> {
    GeneratorRegistry::default()
        .with_language(GreyScriptGenerator)
        .generate(target)
        .map(|files| {
            files
                .into_iter()
                .map(|file| (file.display_path(&target.output), file.text))
                .collect()
        })
        .map_err(|error| error.to_string())
}

fn create_generated_folder() -> GeneratedFolder {
    GeneratedFolder::create_greyscript(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/generated"),
        "typeport-generator-greyscript",
    )
}

#[test]
fn should_generate_a_schema_folder_at_its_newest_minor() {
    let mut target = create_target("libs/typecast/rs/typecast-termbase/tests/fixtures/minors");

    for option in [
        "encoders=[\"Shape\"]",
        "decoders=[\"Report\"]",
        "header=\"// Generated from {source}.\\n#import termbase from \\\"greybel:termbase\\\"\\n\\n\"",
    ] {
        target.insert_option(option).expect("the option is set");
    }

    let files = generate(&target).expect("the target generates");

    assert_eq!(files.len(), 1);
    assert_eq!(files[0].0, "minors.src");
    assert!(files[0].1.starts_with(
        "// Generated from minors 1.1.\n#import termbase from \"greybel:termbase\"\n\nconst {"
    ));
    assert!(files[0].1.contains("\nexport MINOR = 1\n"));
    create_generated_folder().assert_up_to_date("minors.src", &files[0].1);
}

#[test]
fn should_export_the_indexes_of_tagged_variants() {
    let schema = Schema::parse(DRAWING).expect("the schema parses");
    let module = SchemaModule::from_schema(ModuleName::new("drawing"), &schema, "drawing")
        .with_codecs(CodecSet::new(["termbase"]));
    let options = GreyScriptOptions::default()
        .with_encoders(&["Command"])
        .with_variant_set(VariantSet {
            name: "DRAWING_COMMANDS".to_owned(),
            union: "Command".to_owned(),
            tag: "drawing".to_owned(),
            comment: "The variant indexes of the `@drawing` commands.".to_owned(),
        })
        .with_variant_set(VariantSet {
            name: "NO_COMMANDS".to_owned(),
            union: "Command".to_owned(),
            tag: "absent".to_owned(),
            comment: String::new(),
        });
    let files = GreyScriptGenerator
        .generate_schema(&module, &options)
        .expect("the schema generates");

    assert_eq!(files[0].path, Path::new("drawing.src"));
    assert!(files[0].text.ends_with(
        "\n// The variant indexes of the `@drawing` commands.\nexport DRAWING_COMMANDS = {1: 1, 3: 1}\n\nexport NO_COMMANDS = {}\n"
    ));
    create_generated_folder().assert_up_to_date("drawing.src", &files[0].text);
}

#[test]
fn should_reject_variant_sets_of_items_that_arent_unions() {
    let schema = Schema::parse(DRAWING).expect("the schema parses");
    let module = SchemaModule::from_schema(ModuleName::new("drawing"), &schema, "drawing 1.0")
        .with_codecs(CodecSet::new(["termbase"]));
    let options = GreyScriptOptions::default().with_variant_set(VariantSet {
        name: "SET".to_owned(),
        union: "Line".to_owned(),
        tag: "drawing".to_owned(),
        comment: String::new(),
    });

    assert_eq!(
        GreyScriptGenerator
            .generate_schema(&module, &options)
            .unwrap_err()
            .to_string(),
        "drawing 1.0: the variant set `SET` names `Line`, which isn't a union of the schema"
    );
}

#[test]
fn should_name_the_unsupported_item_of_a_schema() {
    let mut target = create_target("libs/typecast/rs/typecast-termbase/tests/fixtures/scene");

    target
        .insert_option("decoders=[\"Shape\"]")
        .expect("the option is set");

    assert_eq!(
        generate(&target).unwrap_err(),
        "scene 1.0: the GreyScript codec doesn't support decoding unit lists"
    );
}

#[test]
fn should_require_the_termbase_codec_and_reject_protocols() {
    let mut target = create_target("libs/typecast/rs/typecast-termbase/tests/fixtures/minors");

    target.codecs = CodecSet::default();

    assert_eq!(
        generate(&target).unwrap_err(),
        "the `greyscript` generator writes the termbase codec; set `codecs = [\"termbase\"]`"
    );

    let mut target = create_target("libs/duplex/fixtures/calculator");

    target.role = Some(Role::Provider);

    assert_eq!(
        generate(&target).unwrap_err(),
        "the `greyscript` generator doesn't write the `provider` role; its roles are none"
    );
}
