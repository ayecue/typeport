use std::path::Path;

use duplex_test_support::generation::OutputFolder;
use typecast_termbase_greyscript::{GreyScriptCodec, UnsupportedItem};
use typecast_termbase_layout::TermbaseLayout;
use typedef_schema::{Schema, VersionHistory};

fn load_fixture(name: &str) -> VersionHistory<Schema> {
    let folder = Path::new(env!("TYPECAST"))
        .join("rs/typecast-termbase/tests/fixtures")
        .join(name);

    VersionHistory::<Schema>::load(&folder).expect("the fixture loads")
}

fn generate(
    name: &str,
    minor: Option<u16>,
    encoders: &[&str],
    decoders: &[&str],
) -> Result<String, UnsupportedItem> {
    let history = load_fixture(name);
    let version = history.latest().expect("a version");
    let layout = TermbaseLayout::new(&version.definition, &version.additions)
        .expect("the fixture has a termbase layout");

    GreyScriptCodec::new(&layout, minor.unwrap_or(version.version.minor))
        .generate(encoders, decoders)
}

fn create_output_folder() -> OutputFolder {
    OutputFolder::create_greyscript(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/generated"),
        "typecast-termbase-greyscript",
    )
}

#[test]
fn should_generate_the_encoders_and_decoders_of_each_minor() {
    let output_folder = create_output_folder();

    for minor in [0, 1] {
        let code = generate("minors", Some(minor), &["Shape"], &["Report"])
            .expect("the fixture has only GreyScript-encodable items");

        assert!(code.contains(&format!("\nexport MINOR = {minor}\n")));
        output_folder.assert_up_to_date(format!("minors.minor{minor}.src"), code);
    }
}

#[test]
fn should_generate_the_encoders_of_every_layout_part() {
    let code = generate("scene", None, &["Shape"], &[])
        .expect("the fixture's unions are GreyScript-encodable");

    create_output_folder().assert_up_to_date("scene.src", code);
}

#[test]
fn should_reject_decoders_of_unit_lists() {
    assert_eq!(
        generate("scene", None, &[], &["Shape"]),
        Err(UnsupportedItem("decoding unit lists".to_owned()))
    );
}

#[test]
fn should_reject_names_that_arent_unions() {
    assert_eq!(
        generate("minors", None, &["Note"], &[]),
        Err(UnsupportedItem(
            "`Note`, which isn't a union of the schema".to_owned()
        ))
    );
    assert_eq!(
        generate("minors", None, &[], &["Missing"])
            .unwrap_err()
            .to_string(),
        "the GreyScript codec doesn't support `Missing`, which isn't a union of the schema"
    );
}

#[test]
fn should_define_the_runtime_module() {
    for name in [
        "termbase.uint",
        "termbase.units",
        "termbase.escape",
        "termbase.unescape",
    ] {
        assert!(
            GreyScriptCodec::RUNTIME.contains(&format!("\n{name} = function(")),
            "the runtime defines {name}"
        );
    }
}
