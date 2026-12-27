use typecast_termbase_greyscript::{GreyScriptCodec, UnsupportedItem};

use crate::support::greyscript::GeneratorFixture;

#[test]
fn should_generate_the_encoders_and_decoders_of_each_minor() {
    let output_folder = GeneratorFixture::create_output_folder();

    for minor in [0, 1] {
        let code = GeneratorFixture::generate("minors", Some(minor), &["Shape"], &["Report"])
            .expect("the fixture has only GreyScript-encodable items");

        assert!(code.contains(&format!("\nexport MINOR = {minor}\n")));
        output_folder.assert_up_to_date(format!("minors.minor{minor}.src"), code);
    }
}

#[test]
fn should_generate_the_encoders_of_every_layout_part() {
    let code = GeneratorFixture::generate("scene", None, &["Shape"], &[])
        .expect("the fixture's unions are GreyScript-encodable");

    GeneratorFixture::create_output_folder().assert_up_to_date("scene.src", code);
}

#[test]
fn should_reject_decoders_of_unit_lists() {
    assert_eq!(
        GeneratorFixture::generate("scene", None, &[], &["Shape"]),
        Err(UnsupportedItem("decoding unit lists".to_owned()))
    );
}

#[test]
fn should_reject_names_that_arent_unions() {
    assert_eq!(
        GeneratorFixture::generate("minors", None, &["Note"], &[]),
        Err(UnsupportedItem(
            "`Note`, which isn't a union of the schema".to_owned()
        ))
    );
    assert_eq!(
        GeneratorFixture::generate("minors", None, &[], &["Missing"])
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
