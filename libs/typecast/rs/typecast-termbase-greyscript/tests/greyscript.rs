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

#[test]
fn should_reject_unsupported_types_duplicate_variants_and_empty_unions() {
    use typecast_termbase_layout::TermbaseLayout;
    use typedef_schema::{AdditionTable, Schema};

    let empty = AdditionTable::EMPTY;
    let bytes_schema = Schema::parse("union U { A { data: bytes } }").unwrap();

    assert!(TermbaseLayout::new(&bytes_schema, &empty).is_err());

    let record_schema = Schema::parse("union U { A { items: record<string, u32> } }").unwrap();

    assert!(TermbaseLayout::new(&record_schema, &empty).is_err());

    let nested_union =
        Schema::parse("union Inner { X }\nunion Outer { A { inner: Inner } }").unwrap();
    let nested_layout = TermbaseLayout::new(&nested_union, &empty).unwrap();

    assert!(
        GreyScriptCodec::new(&nested_layout, 0)
            .generate(&["Outer"], &[])
            .is_err()
    );

    let dup_variants = Schema::parse("union First { Ping }\nunion Second { Ping }").unwrap();
    let dup_layout = TermbaseLayout::new(&dup_variants, &empty).unwrap();
    let disambiguated = GreyScriptCodec::new(&dup_layout, 0)
        .generate(&["First", "Second"], &[])
        .expect("shared variant names across unions are prefixed with union names");

    assert!(
        disambiguated.contains("encode_first_ping"),
        "{disambiguated}"
    );
    assert!(
        disambiguated.contains("encode_second_ping"),
        "{disambiguated}"
    );

    let reserved_field =
        Schema::parse("struct S { end: u32, for: string }\nunion U { A { s: S } }").unwrap();
    let reserved_layout = TermbaseLayout::new(&reserved_field, &empty).unwrap();

    assert_eq!(
        GreyScriptCodec::new(&reserved_layout, 0).generate(&["U"], &["U"]),
        Err(UnsupportedItem(
            "the name `end`, which GreyScript reserves".to_owned()
        ))
    );
}
