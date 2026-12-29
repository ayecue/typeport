use typedef_rs::RustCodec;
use typedef_schema::{AdditionTable, MigrationSurvey, Schema, Version};
use typedef_test_support::{SchemaFixture, TempRoot};

use crate::support::Support;

#[test]
fn should_list_runtime_crates_and_declared_field_table_names_per_payload_kind() {
    let schema = SchemaFixture::parse(
        "struct Point { x: u32 }\nunion Shape { Dot, Size(u32), Rect { w: u32, h: u32 } }\nenum Color { Red, Blue }",
    );

    Support::with_codec(&schema, &AdditionTable::EMPTY, |codec| {
        assert_eq!(
            codec.list_runtime_crates(),
            ["typecast_core", "typecast_json"]
        );
        assert_eq!(
            codec.list_declared_names(schema.find_declaration("Point").expect("Point")),
            ["PointJsonFieldTable".to_owned()]
        );
        assert_eq!(
            codec.list_declared_names(schema.find_declaration("Shape").expect("Shape")),
            ["ShapeRectJsonFieldTable".to_owned()]
        );
        assert_eq!(
            codec.list_declared_names(schema.find_declaration("Color").expect("Color")),
            Vec::<String>::new()
        );
    });
}

#[test]
fn should_emit_three_decode_field_shapes_and_flatten_field_table_dispatch() {
    let empty = SchemaFixture::parse("struct Empty {}");
    let empty_text = Support::render(&empty, &AdditionTable::EMPTY, "Empty");

    assert!(
        empty_text.contains("pubstructEmptyJsonFieldTable"),
        "{empty_text}"
    );
    assert!(empty_text.contains("Ok(false)"), "{empty_text}");

    let mut one = SchemaFixture::parse("struct One { value_name: u32 }");

    SchemaFixture::field_mut(&mut one, "One", "value_name").previous_name =
        Some("old_name".to_owned());

    let one_text = Support::render(&one, &AdditionTable::EMPTY, "One");

    assert!(
        one_text.contains("ifkey==\"valueName\"||key==\"oldName\""),
        "{one_text}"
    );
    assert!(
        one_text.contains("read_field(&mutself.value_name,"),
        "{one_text}"
    );
    assert!(!one_text.contains("matchkey{"), "{one_text}");

    let two = SchemaFixture::parse("struct Two { a: u32, b: u32 }");
    let two_text = Support::render(&two, &AdditionTable::EMPTY, "Two");

    assert!(two_text.contains("matchkey{\"a\"=>{reader.read_field(&mutself.a,&Validation::Any)?;}\"b\"=>{reader.read_field(&mutself.b,&Validation::Any)?;}_=>returnOk(false),}"), "{two_text}");

    let flat = SchemaFixture::parse(
        "struct Inner { x: u32 }\nstruct Other { y: u32 }\nstruct Outer { flatten inner: Inner, extra: u32 }\nstruct OnlyFlat { flatten first: Inner, flatten second: Other }",
    );

    let outer_text = Support::render(&flat, &AdditionTable::EMPTY, "Outer");

    assert!(
        outer_text.contains("inner:<InnerasJsonStruct>::FieldTable"),
        "{outer_text}"
    );
    assert!(
        outer_text.contains("decode_field(&mutself.inner,key,reader)?"),
        "{outer_text}"
    );
    assert!(
        outer_text.contains("encode_fields(&self.inner,writer)?"),
        "{outer_text}"
    );
    assert!(
        outer_text.contains("finish_fields(fields.inner,reader,object)?"),
        "{outer_text}"
    );

    let only_flat_text = Support::render(&flat, &AdditionTable::EMPTY, "OnlyFlat");

    assert!(only_flat_text.contains("Ok(<InnerasJsonStruct>::decode_field(&mutself.first,key,reader)?||<OtherasJsonStruct>::decode_field(&mutself.second,key,reader)?)"), "{only_flat_text}");
}

#[test]
fn should_choose_cheapest_fallbacks_and_skip_defaults_on_optional_fields() {
    let schema = SchemaFixture::parse(
        "struct Nested { v: u32 = 1 }\nstruct Defaults { n: u32 = 5, list_empty: list<u32> = [], list_items: list<u32> = [1, 2], text: string = \"hi\", nested: Nested = {}, plain_optional?: string, required: bool }",
    );

    let text = Support::render(&schema, &AdditionTable::EMPTY, "Defaults");

    assert!(text.contains("fields.n.unwrap_or(5)"), "{text}");
    assert!(
        text.contains("fields.list_empty.unwrap_or_default()"),
        "{text}"
    );
    assert!(
        text.contains("fields.list_items.unwrap_or_else(||vec![1,2])"),
        "{text}"
    );
    assert!(
        text.contains("fields.text.unwrap_or_else(||\"hi\".into())"),
        "{text}"
    );
    assert!(text.contains("fields.nested.unwrap_or_default()"), "{text}");
    assert!(
        text.contains("plain_optional:fields.plain_optional,"),
        "{text}"
    );
    assert!(text.contains("MissingField(\"required\")"), "{text}");
}

#[test]
fn should_generate_fills_for_constant_copy_and_map_with_missing_source_failures() {
    let mut schema = SchemaFixture::parse(
        "struct Sample { source_num: u32, source_str: string, flag: bool, target_const: u32, copy_num: u32, copy_str: string, mapped: u32 }",
    );
    let mut additions = AdditionTable::default();

    for (name, response) in [
        ("target_const", "constant 4"),
        ("copy_num", "copy source_num"),
        ("copy_str", "copy source_str"),
        ("mapped", "map flag true=10,false=20"),
    ] {
        let fill = MigrationSurvey::<Schema>::parse_fill(response).expect("a fill");

        SchemaFixture::set_fill(&mut schema, "Sample", name, fill);
        additions.set_field(SchemaFixture::field(&schema, "Sample", name).id, 1);
    }

    let text = Support::render(&schema, &additions, "Sample");

    assert!(
        text.contains("target_const:fields.target_const.unwrap_or(4)"),
        "{text}"
    );
    for (target, source, key, value) in [
        ("copy_num", "source_num", "sourceNum", "*source"),
        ("copy_str", "source_str", "sourceStr", "source.clone()"),
        ("mapped", "flag", "flag", "matchsource{true=>10,false=>20,}"),
    ] {
        let branch = format!(
            "{target}:matchfields.{target}{{Some(value)=>value,None=>matchfields.{source}.as_ref(){{\
             Some(source)=>{value},None=>{{returnErr(reader.fail_at(object,typecast_json::DecodeFailure::MissingField(\"{key}\")));}}"
        );

        assert!(text.contains(&branch), "missing {branch} in {text}");
    }
}

#[test]
fn should_distinguish_requires_object_for_optional_and_defaulted_fields_and_guard_minors() {
    let optional_all = SchemaFixture::parse("struct Loose { a?: u32, b: u32 = 1 }");
    let loose_text = Support::render(&optional_all, &AdditionTable::EMPTY, "Loose");

    assert!(
        loose_text
            .contains("fnfinish_fields(fields:LooseJsonFieldTable,_:&JsonReader<'_>,_:JsonOffset)"),
        "{loose_text}"
    );
    assert!(
        loose_text.contains("Ok(Self{a:fields.a,b:fields.b.unwrap_or(1)})"),
        "{loose_text}"
    );
    assert!(
        loose_text.contains("ifletSome(value)=&self.a{writer.write_key(\"a\");Encode::<Json>::encode(value,writer)?;}"),
        "{loose_text}"
    );

    let required_some = SchemaFixture::parse("struct Strict { a?: u32, b: u32 }");
    let strict_text = Support::render(&required_some, &AdditionTable::EMPTY, "Strict");

    assert!(
        strict_text.contains(
            "fnfinish_fields(fields:StrictJsonFieldTable,reader:&JsonReader<'_>,object:JsonOffset)"
        ),
        "{strict_text}"
    );
    assert!(strict_text.contains("Ok(Self{a:fields.a,b:matchfields.b{Some(value)=>value,None=>{returnErr(reader.fail_at(object,typecast_json::DecodeFailure::MissingField(\"b\")));}}})"), "{strict_text}");

    let minor_schema = SchemaFixture::parse("struct M { base: u32, later: u32 = 2 }");
    let mut additions = AdditionTable::default();

    additions.set_field(SchemaFixture::field(&minor_schema, "M", "later").id, 3);

    let minor_text = Support::render(&minor_schema, &additions, "M");

    assert!(minor_text.contains("ifwriter.minor()>=3{writer.write_key(\"later\");Encode::<Json>::encode(&self.later,writer)?;}"), "{minor_text}");
}

#[test]
fn should_emit_const_validation_only_for_constrained_shapes() {
    let schema = SchemaFixture::parse(
        "struct V { plain: u32, ranged: u32(1..=5), text: string(match \"[a-z]+\") }",
    );
    let text = Support::render(&schema, &AdditionTable::EMPTY, "V");

    for branch in [
        r#""plain"=>{reader.read_field(&mutself.plain,&Validation::Any)?;}"#,
        r#""ranged"=>{constVALIDATION:Validation=Validation::Integer{min:1,max:5};reader.read_field(&mutself.ranged,&VALIDATION)?;}"#,
        r#""text"=>{constVALIDATION:Validation=Validation::Length{min:0,max:4294967295,pattern:Some(&__TYPEDEF_PATTERN_0)};reader.read_field(&mutself.text,&VALIDATION)?;}"#,
    ] {
        assert!(text.contains(branch), "missing {branch} in {text}");
    }
}

#[test]
fn should_wrap_imported_cross_minor_field_types_in_write_at_minor() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema(
        "level",
        &[
            ("1.0", "struct Limit { a: u8 }"),
            ("1.1", "struct Limit { a: u8, b: u8 = 1 }"),
        ],
    );

    let mut library = root.library();
    let versions = library
        .build_versions::<Schema>(
            "settings",
            &[
                (
                    Version::new(1, 0),
                    "use level 1.0;\nstruct S { limit: Limit }",
                ),
                (
                    Version::new(1, 1),
                    "use level 1.0;\nstruct S { limit: Limit }",
                ),
                (
                    Version::new(1, 2),
                    "use level 1.1;\nstruct S { limit: Limit }",
                ),
            ],
        )
        .expect("the importer versions build");
    let version = versions.latest().expect("latest version");
    let text = Support::render(&version.definition, &version.additions, "S");

    assert!(text.contains("writer.write_at_minor(ImportMinorMapping(&[0,0,1]).resolve(writer.minor()),|writer|{Encode::<Json>::encode(&self.limit,writer)?;Ok(())})?;"), "{text}");
}

#[test]
fn should_generate_union_version_guards_and_validate_variant_counts() {
    let schema = SchemaFixture::parse(
        "union U { Unit, Bounded(u8(1..=3)), OptFields { x?: u32 }, ReqFields { y: string }, Val(u32) }",
    );
    let mut additions = AdditionTable::default();

    additions.set_variant(SchemaFixture::variant_id(&schema, "U", "Val"), 2);

    let text = Support::render(&schema, &additions, "U");

    assert!(text.contains("writer.begin_object();matchself{"), "{text}");
    assert!(
        text.contains("writer.begin_object();writer.end_object();"),
        "{text}"
    );
    assert!(text.contains("Self::Val(value)=>{ifwriter.minor()<2{returnErr(typecast_json::Error::Encode(typecast_json::EncodeFailure::Unavailable));}writer.write_key(\"Val\");"), "{text}");
    assert!(
        text.contains(
            "Self::Bounded(ValidatedDecode::<Json>::decode_with_validation(reader,&VALIDATION)?)"
        ),
        "{text}"
    );
    assert!(text.contains("Self::OptFields{"), "{text}");
    assert!(text.contains("UOptFieldsJsonFieldTable"), "{text}");
    assert!(text.contains("UReqFieldsJsonFieldTable"), "{text}");
    assert!(
        text.contains("UnknownVariant{variant:variant.to_owned(),name:\"U\","),
        "{text}"
    );
    assert!(text.contains("matchvalue{Some(value)ifcount==1=>Ok(value),_=>Err(reader.fail_at(object,typecast_json::DecodeFailure::VariantCount)),}"), "{text}");
}

#[test]
fn should_generate_enumeration_since_match_only_when_needed_and_kebab_case_texts() {
    let plain_schema = SchemaFixture::parse("enum Plain { One, Two }");
    let plain_text = Support::render(&plain_schema, &AdditionTable::EMPTY, "Plain");

    assert!(!plain_text.contains("letsince=match"), "{plain_text}");
    assert!(plain_text.contains("implJsonKeyforPlain"), "{plain_text}");
    assert!(
        plain_text.contains(
            "UnknownMember{member:member.to_owned(),name:\"Plain\",members:&[\"One\",\"Two\"],"
        ),
        "{plain_text}"
    );
    assert!(plain_text.contains("read_str()?"), "{plain_text}");

    let tagged_schema = SchemaFixture::parse(
        "const tag kebab_case on enum;\n@kebab_case enum Action { StartNow, StopNow }",
    );
    let mut tagged_additions = AdditionTable::default();

    tagged_additions.set_member(
        SchemaFixture::member_id(&tagged_schema, "Action", "StopNow"),
        5,
    );

    let tagged_text = Support::render(&tagged_schema, &tagged_additions, "Action");

    assert!(tagged_text.contains(r#"writer.write_string(matchself{Self::StartNow=>"start-now",Self::StopNow=>"stop-now",});"#), "{tagged_text}");
    assert!(
        tagged_text.contains("letsince=matchself{Self::StartNow=>0,Self::StopNow=>5,};"),
        "{tagged_text}"
    );
    assert!(tagged_text.contains("ifwriter.minor()<since{returnErr(typecast_json::Error::Encode(typecast_json::EncodeFailure::Unavailable));}"), "{tagged_text}");
}
