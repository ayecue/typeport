use std::panic::{AssertUnwindSafe, catch_unwind};

use quote::quote;
use typecast_binary_layout::BinaryLayout;
use typecast_binary_layout_rs::{BinaryTypeMapper, Form, StandaloneBinaryCodec};
use typedef_rs::runtime::{STD_BTREE_MAP, STD_COW, STD_OPTION, STD_STRING, STD_VEC, TYPEDEF_BYTES};
use typedef_rs::{ImportModuleTable, RuntimeImportTable};
use typedef_schema::{Length, Schema, TypeShape, Value};
use typedef_test_support::{PanicMessage, RustSource, SchemaFixture, TempRoot};

use crate::support::{ADDITIONS, AppendCodec, Support, TestCodec};

#[test]
fn should_panic_on_flag_width_mismatch_and_check_codec_struct_toggles() {
    let schema = SchemaFixture::parse(
        "struct Local { a: u32 }\nenum Color { A, B }\nstruct UsesList { items: list<Local> }",
    );
    let wide_layout = BinaryLayout::with_flag_width(
        &schema,
        &ADDITIONS,
        BinaryLayout::REVISION,
        typecast_binary_layout::FlagWidth::new(16),
    )
    .expect("a wide layout");
    let runtime = RuntimeImportTable::new();

    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = BinaryTypeMapper::new(&TestCodec, &wide_layout, None, &runtime);
    }))
    .expect_err("flag width mismatch panics");

    assert!(PanicMessage::text(panic.as_ref()).contains("the layout has the codec's flag width"));

    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let plain_mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);

    assert!(!plain_mapper.uses_codec_structs());
    assert!(!plain_mapper.is_local_declaration("Local"));
    assert!(!plain_mapper.uses_local_codec(&TypeShape::Struct("Local")));

    let struct_mapper =
        BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime).with_codec_structs();

    assert!(struct_mapper.uses_codec_structs());
    assert!(struct_mapper.is_local_declaration("Local"));
    assert!(!struct_mapper.is_local_declaration("Missing"));
    assert!(struct_mapper.uses_local_codec(&TypeShape::Struct("Local")));
    assert!(struct_mapper.uses_local_codec(&TypeShape::Enumeration("Color")));
    assert!(!struct_mapper.uses_local_codec(&TypeShape::Struct("Missing")));

    let list_ty = SchemaFixture::field_shape(&schema, "UsesList", "items");

    assert!(struct_mapper.uses_local_codec(&list_ty));
    assert!(!plain_mapper.uses_local_codec(&list_ty));

    let value_record = TypeShape::Record {
        key: Box::new(TypeShape::Bool),
        value: Box::new(TypeShape::Struct("Local")),
        length: Length::ANY,
    };

    assert!(struct_mapper.uses_local_codec(&value_record));

    let neither_record = TypeShape::Record {
        key: Box::new(TypeShape::Bool),
        value: Box::new(TypeShape::Bool),
        length: Length::ANY,
    };

    assert!(!struct_mapper.uses_local_codec(&neither_record));
}

#[test]
fn should_treat_imported_declarations_as_non_local_even_with_codec_structs() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema("level", &[("1.0", "struct Limit { a: u8 }")]);

    let mut library = root.library();
    let schema = Schema::parse_in(
        "use level 1.0;\nstruct Local { limit: Limit }",
        &mut library,
    )
    .expect("the schema with import parses");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);

    assert!(layout.find_type("Limit").is_some());

    let runtime = RuntimeImportTable::new();
    let imports =
        ImportModuleTable::new([(String::from("level"), Support::path("crate::level_mod"))]);

    let no_imports =
        BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime).with_codec_structs();

    assert!(!no_imports.is_local_declaration("Limit"));
    assert!(no_imports.is_local_declaration("Local"));
    assert!(!no_imports.uses_local_codec(&TypeShape::Struct("Limit")));

    let with_imports = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime)
        .with_imports(&imports)
        .with_codec_structs();

    assert_eq!(
        with_imports.map_declared_ref("Limit").to_string(),
        quote!(crate::level_mod::LimitRef<'a>).to_string()
    );
    assert_eq!(
        no_imports.map_declared_ref("Limit").to_string(),
        quote!(LimitRef<'a>).to_string()
    );
}

#[test]
fn should_format_codec_idents_and_pick_encoder_ident() {
    assert_eq!(
        BinaryTypeMapper::format_codec_ident("MyType").to_string(),
        "MyTypeCodec"
    );
    assert_eq!(
        BinaryTypeMapper::format_codec_ident("reader.Ruler").to_string(),
        "RulerCodec"
    );
    assert_eq!(
        BinaryTypeMapper::format_codec_ident("a.b.LongName").to_string(),
        "LongNameCodec"
    );

    let schema = SchemaFixture::parse("struct CodecEncoder { text: string }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let type_module = Support::path("types");
    let mapper = BinaryTypeMapper::new(&AppendCodec, &layout, Some(&type_module), &runtime)
        .with_codec_structs();
    let codec = StandaloneBinaryCodec::new(&mapper);

    assert_eq!(
        codec.list_declared_names(),
        ["CodecEncoderCodec", "CodecEncoderRef", "CodecEncoder"]
    );

    let items = RustSource::compact(&codec.generate_module_items());

    assert!(items.contains("structCodecEncoder<'a,T:?Sized,F>"));
    assert!(items.contains("pubstructCodecEncoderCodec;"));
    assert!(items.contains("pubstructCodecEncoderRef<'a>"));
    assert!(items.contains("pubfnencode(value:&types::CodecEncoder,writer:&mutWireWriter)"));
    assert!(items.contains("writer.append(&CodecEncoder(value,Self::encode_append))"));
}

#[test]
fn should_map_declared_refs_for_local_standalone_module_and_imported_types() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema("level", &[("1.0", "struct Limit { a: u8 }")]);

    let mut library = root.library();
    let schema = library
        .build_versions::<Schema>(
            "settings",
            &[(
                typedef_schema::Version::new(1, 0),
                "use level 1.0;\nstruct Point { x: u32 }\nstruct Holder { p: Point, l: Limit }",
            )],
        )
        .expect("the schema builds");
    let version = schema.latest().expect("latest");
    let layout = BinaryLayout::new(&version.definition, &version.additions);
    let runtime = RuntimeImportTable::new();
    let imports =
        ImportModuleTable::new([(String::from("level"), Support::path("crate::level_types"))]);
    let type_module = Support::path("wire_types");

    let no_structs = BinaryTypeMapper::new(&TestCodec, &layout, Some(&type_module), &runtime);

    assert_eq!(
        no_structs.map_declared_ref("Point").to_string(),
        quote!(wire_types::PointRef<'a>).to_string()
    );

    let with_structs = BinaryTypeMapper::new(&TestCodec, &layout, Some(&type_module), &runtime)
        .with_imports(&imports)
        .with_codec_structs();

    assert_eq!(
        with_structs.map_declared_ref("Point").to_string(),
        quote!(PointRef<'a>).to_string()
    );
    assert_eq!(
        with_structs.map_declared_ref("Limit").to_string(),
        quote!(crate::level_types::LimitRef<'a>).to_string()
    );
}

#[test]
fn should_map_cow_types_for_strings_lists_nullable_and_plain_fallbacks() {
    let schema = SchemaFixture::parse(
        "struct S { s: string, list: list<string>, opt: string?, n: u32, u16s: string<utf16le> }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);
    let [std_cow, std_option] = runtime.items([STD_COW, STD_OPTION]);

    for (field, expected) in [
        ("s", quote!(#std_cow<'a, str>)),
        ("list", quote!(#std_cow<'a, [String]>)),
        ("opt", quote!(#std_option<#std_cow<'a, str>>)),
        ("n", quote!(u32)),
        ("u16s", quote!(#std_cow<'a, str>)),
    ] {
        let shape = SchemaFixture::field_shape(&schema, "S", field);

        Support::assert_same_tokens(&mapper.map_cow_type(&shape), &expected);
    }
}

#[test]
fn should_map_reference_types_distinguishing_utf8_utf16le_and_plain_structs() {
    let schema = SchemaFixture::parse(
        "struct Plain { a: u32 }\nstruct Rich { text: string }\nstruct S { utf8: string, utf16: string<utf16le>, b: bytes, l: list<string>, m: record<string, bytes>, p: Plain?, r: Rich, n: u8 }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);
    let [std_cow, std_option, std_vec, std_btree_map] =
        runtime.items([STD_COW, STD_OPTION, STD_VEC, STD_BTREE_MAP]);

    let cases = [
        ("utf8", quote!(&'a str)),
        ("utf16", quote!(#std_cow<'a, str>)),
        ("b", quote!(&'a [u8])),
        ("l", quote!(#std_vec<&'a str>)),
        ("m", quote!(#std_btree_map<&'a str, &'a [u8]>)),
        ("p", quote!(#std_option<Plain>)),
        ("r", quote!(RichRef<'a>)),
        ("n", quote!(u8)),
    ];

    for (field, expected) in cases {
        let shape = SchemaFixture::field_shape(&schema, "S", field);

        assert_eq!(
            RustSource::compact(&mapper.map_reference(&shape)),
            RustSource::compact(&expected),
            "{field}"
        );
    }

    assert!(mapper.is_plain(SchemaFixture::field_shape(&schema, "S", "p").non_null()));
    assert!(!mapper.is_plain(&SchemaFixture::field_shape(&schema, "S", "r")));
}

#[test]
fn should_terminate_plainness_checks_on_recursive_type_cycles() {
    let schema = SchemaFixture::parse(
        "struct A { b: list<B>, n: u32 }\nstruct B { a: list<A> }\nstruct WithText { t: string }\nstruct OnlyBytes { b: bytes }\nstruct Plain { p: u32 }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);

    assert!(mapper.is_plain(&TypeShape::Struct("A")));
    assert!(mapper.is_plain(&TypeShape::Struct("B")));
    assert!(!mapper.is_plain(&TypeShape::Struct("WithText")));

    let list_of_a = TypeShape::List(Box::new(TypeShape::Struct("A")), Length::ANY);

    assert!(mapper.is_plain(&list_of_a));

    assert!(!BinaryTypeMapper::has_borrowed_fields(
        Support::struct_fields(&layout, "Plain")
    ));
    assert!(!BinaryTypeMapper::has_borrowed_fields(
        Support::struct_fields(&layout, "OnlyBytes")
    ));
    assert!(BinaryTypeMapper::has_borrowed_fields(
        Support::struct_fields(&layout, "WithText")
    ));
    assert!(BinaryTypeMapper::has_borrowed_fields(
        Support::struct_fields(&layout, "A")
    ));
}

#[test]
fn should_compute_is_copy_across_forms_with_ref_borrow_overrides() {
    let schema = SchemaFixture::parse(
        "struct S { utf8: string, utf16: string<utf16le>, b: bytes, opt: string?, n: u32, l: list<u32> }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);
    let shape = |field| SchemaFixture::field_shape(&schema, "S", field);

    assert!(mapper.is_copy(&shape("utf8"), Form::Ref));
    assert!(!mapper.is_copy(&shape("utf8"), Form::Value));
    assert!(!mapper.is_copy(&shape("utf8"), Form::Reference));

    assert!(!mapper.is_copy(&shape("utf16"), Form::Ref));
    assert!(mapper.is_copy(&shape("b"), Form::Ref));
    assert!(!mapper.is_copy(&shape("b"), Form::Value));
    assert!(mapper.is_copy(&shape("opt"), Form::Ref));
    assert!(!mapper.is_copy(&shape("opt"), Form::Value));
    assert!(mapper.is_copy(&shape("n"), Form::Value));
    assert!(!mapper.is_copy(&shape("l"), Form::Ref));
}

#[test]
fn should_convert_values_and_optional_values_to_owned_across_forms() {
    let schema = SchemaFixture::parse(
        "struct Rich { s: string }\nstruct S { s: string, ns: string?, b: bytes, plain_list: list<u32>, str_list: list<string>, map: record<string, string>, r: Rich, n: u32 }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);
    let [std_cow, std_string, typedef_bytes, std_vec] =
        runtime.items([STD_COW, STD_STRING, TYPEDEF_BYTES, STD_VEC]);

    let value_of = |field: &str, form: Form| {
        let shape = SchemaFixture::field_shape(&schema, "S", field);

        mapper.to_owned_value(&quote!(input), &shape, form)
    };
    let opt_of = |field: &str, form: Form| {
        let shape = SchemaFixture::field_shape(&schema, "S", field);

        mapper.to_owned_optional_value(&quote!(input), &shape, form)
    };

    Support::assert_same_tokens(
        &value_of("s", Form::Reference),
        &quote!(#std_cow::Owned(#std_string::from(input))),
    );
    Support::assert_same_tokens(&value_of("s", Form::Ref), &quote!(#std_string::from(input)));
    Support::assert_same_tokens(
        &value_of("b", Form::Reference),
        &quote!(#typedef_bytes(#std_vec::from(input))),
    );
    Support::assert_same_tokens(&value_of("plain_list", Form::Value), &quote!(input));
    Support::assert_same_tokens(
        &value_of("plain_list", Form::Reference),
        &quote!(#std_cow::Owned(input)),
    );
    Support::assert_same_tokens(
        &value_of("str_list", Form::Value),
        &quote!(input.into_iter().map(#std_string::from).collect()),
    );
    Support::assert_same_tokens(
        &value_of("str_list", Form::Reference),
        &quote!(#std_cow::Owned(input.into_iter().map(#std_string::from).collect())),
    );
    Support::assert_same_tokens(
        &value_of("map", Form::Value),
        &quote!(input.into_iter().map(|(key, value)| (#std_string::from(key), #std_string::from(value))).collect()),
    );
    Support::assert_same_tokens(&value_of("r", Form::Value), &quote!(input.into_owned()));
    Support::assert_same_tokens(&value_of("n", Form::Value), &quote!(input));

    Support::assert_same_tokens(
        &opt_of("s", Form::Value),
        &quote!(input.map(#std_string::from)),
    );
    Support::assert_same_tokens(
        &opt_of("s", Form::Reference),
        &quote!(input.map(|value| #std_cow::Owned(#std_string::from(value)))),
    );
    Support::assert_same_tokens(
        &opt_of("ns", Form::Value),
        &quote!(input.map(|value| value.map(#std_string::from))),
    );
    Support::assert_same_tokens(&opt_of("n", Form::Value), &quote!(input));
}

#[test]
fn should_map_form_values_and_fields_with_optional_wrapping_per_form() {
    let schema = SchemaFixture::parse("struct S { opt: string?, plain: string, n: u32 }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);
    let std_option = runtime.item(STD_OPTION);
    let std_cow = runtime.item(STD_COW);

    let value = Value::Text("hello".to_owned());
    let shape = SchemaFixture::field_shape(&schema, "S", "plain");

    Support::assert_same_tokens(
        &mapper.map_form_value(&value, &shape, Form::Value),
        &quote!("hello".into()),
    );
    Support::assert_same_tokens(
        &mapper.map_form_value(&value, &shape, Form::Reference),
        &quote!("hello".into()),
    );
    Support::assert_same_tokens(
        &mapper.map_form_value(&value, &shape, Form::Ref),
        &quote!("hello"),
    );

    let opt_plan = Support::field_plan(&layout, "S", "opt");
    let plain_plan = Support::field_plan(&layout, "S", "plain");

    Support::assert_same_tokens(
        &mapper.map_field(opt_plan, Form::Ref),
        &quote!(#std_option<&'a str>),
    );
    Support::assert_same_tokens(
        &mapper.map_field(opt_plan, Form::Value),
        &quote!(#std_option<String>),
    );
    Support::assert_same_tokens(
        &mapper.map_field(plain_plan, Form::Reference),
        &quote!(#std_cow<'a, str>),
    );
    Support::assert_same_tokens(&mapper.map_field(plain_plan, Form::Value), &quote!(String));
}

#[test]
fn should_qualify_shadowed_codec_items_with_the_append_runtime() {
    let schema = SchemaFixture::parse("struct S {}");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();

    runtime.declare_names(["Wire", "WireReader", "WireWriter"].map(String::from));

    let mapper = BinaryTypeMapper::new(&AppendCodec, &layout, None, &runtime);
    let items = mapper.codec_items();

    for (item, expected) in [
        (items.codec, quote!(test_wire_append::Wire)),
        (items.reader, quote!(test_wire_append::WireReader)),
        (items.writer, quote!(test_wire_append::WireWriter)),
        (items.error, quote!(test_wire_append::WireError)),
        (
            items.encode_failure,
            quote!(test_wire_append::WireEncodeFailure),
        ),
        (
            items.decode_failure,
            quote!(test_wire_append::WireDecodeFailure),
        ),
    ] {
        Support::assert_same_tokens(&quote!(#item), &expected);
    }

    assert!(runtime.generate_uses().is_empty());
}
