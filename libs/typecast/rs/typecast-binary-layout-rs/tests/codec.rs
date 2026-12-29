use quote::quote;
use typecast_binary_layout::BinaryLayout;
use typecast_binary_layout_rs::{BinaryCodec, BinaryTypeMapper, FieldsCodec, Form};
use typedef_rs::{RuntimeImportTable, RustCodec};
use typedef_schema::UTF16_LE_MARKER;
use typedef_test_support::{RustSource, SchemaFixture};

use crate::support::{ADDITIONS, AppendCodec, Support, TestCodec};

#[test]
fn should_distinguish_recursive_groups_with_and_without_borrowed_fields() {
    use typedef_schema::TypeShape;

    let schema = SchemaFixture::parse(
        "struct A { nodes: list<B>, label: string }
         union B { More { entries: list<A> }, End }
         struct C { children: list<C>, key: u8 }
         union D { Empty, Value(C) }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);

    assert!(!mapper.is_plain(&TypeShape::Union("B")));
    assert!(!mapper.is_plain(&TypeShape::Struct("A")));
    assert!(mapper.is_plain(&TypeShape::Union("D")));
    assert!(mapper.is_plain(&TypeShape::Struct("C")));
    assert!(!mapper.is_plain(&TypeShape::Struct("Missing")));
}

#[test]
fn should_report_runtime_crates_markers_and_declared_names_through_rust_codec() {
    let schema = SchemaFixture::parse(
        "struct Plain { a: u32 }\nstruct Text { s: string }\nenum Color { A, B }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);

    let plain_runtime = RuntimeImportTable::new();
    let plain_mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &plain_runtime);
    let plain_codec = BinaryCodec::new(&plain_mapper);

    assert_eq!(plain_codec.runtime_marker("other"), None);
    assert_eq!(plain_codec.runtime_marker("typecast_core"), None);
    assert_eq!(
        plain_codec.list_runtime_crates(),
        ["typecast_core", "test_wire"]
    );

    let plain_decl = schema.find_declaration("Plain").expect("Plain");
    let text_decl = schema.find_declaration("Text").expect("Text");
    let color_decl = schema.find_declaration("Color").expect("Color");

    assert_eq!(
        plain_codec.list_declared_names(plain_decl),
        Vec::<String>::new()
    );
    assert_eq!(
        plain_codec.list_declared_names(text_decl),
        ["TextRef".to_owned()]
    );
    assert_eq!(
        plain_codec.list_declared_names(color_decl),
        Vec::<String>::new()
    );

    let without_refs = BinaryCodec::new(&plain_mapper).without_reference_types();

    assert_eq!(
        without_refs.list_declared_names(text_decl),
        Vec::<String>::new()
    );

    let append_runtime = RuntimeImportTable::new();
    let append_mapper = BinaryTypeMapper::new(&AppendCodec, &layout, None, &append_runtime);
    let append_codec = BinaryCodec::new(&append_mapper);

    assert_eq!(
        append_codec.list_runtime_crates(),
        ["typecast_core", "test_wire_append"]
    );
    assert_eq!(
        append_codec.runtime_marker("typecast_core"),
        Some("GENERATED_CODE_1_0")
    );

    let utf16_schema = SchemaFixture::parse("struct U { s: string<utf16le> }");
    let utf16_layout = BinaryLayout::new(&utf16_schema, &ADDITIONS);
    let utf16_runtime = RuntimeImportTable::new();
    let utf16_mapper = BinaryTypeMapper::new(&TestCodec, &utf16_layout, None, &utf16_runtime);
    let utf16_codec = BinaryCodec::new(&utf16_mapper);

    assert_eq!(
        utf16_codec.runtime_marker("typecast_core"),
        Some(UTF16_LE_MARKER)
    );
}

#[test]
fn should_toggle_reference_struct_generation_in_type_items() {
    let schema = SchemaFixture::parse("struct Text { s: string, n: u32 }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);
    let declaration = schema.find_declaration("Text").expect("Text");

    let with_refs =
        RustSource::compact(&BinaryCodec::new(&mapper).generate_type_items(declaration));
    let without_refs = RustSource::compact(
        &BinaryCodec::new(&mapper)
            .without_reference_types()
            .generate_type_items(declaration),
    );

    assert!(with_refs.contains("structTextRef"));
    assert!(with_refs.contains("fninto_owned"));
    assert!(!without_refs.contains("structTextRef"));
    assert!(!without_refs.contains("fninto_owned"));
    assert!(without_refs.contains("implDecode<Wire>forText{"));
}

#[test]
fn should_generate_structure_codec_items_for_append_and_non_append_codecs() {
    let schema = SchemaFixture::parse("struct Item { id: u32, label: string(1..=4) }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let fields = Support::struct_fields(&layout, "Item");

    let writer_runtime = RuntimeImportTable::new();

    writer_runtime.declare_names(["Encode", "Decode", "ValidatedDecode"].map(String::from));

    let writer_mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &writer_runtime);
    let writer_codec = BinaryCodec::new(&writer_mapper);
    let writer_structure =
        writer_codec.generate_structure(&quote!(Item), None, fields, Form::Value);
    let writer_compact = RustSource::compact(&writer_structure);

    assert!(writer_compact.contains("fnencode("));
    assert!(!writer_compact.contains("fnencode_append("));
    assert!(writer_compact.contains("impltypecast_core::Encode<Wire>forItem{"));
    assert!(writer_compact.contains("impltypecast_core::Decode<Wire>forItem{"));
    assert!(writer_compact.contains("impltypecast_core::ValidatedDecode<Wire>forItem{"));
    assert!(writer_compact.contains("typecast_core::Decode::<Wire>::decode(reader)"));
    assert!(writer_compact.contains("Result<Self,test_wire::WireError>"));

    let append_runtime = RuntimeImportTable::new();
    let append_mapper = BinaryTypeMapper::new(&AppendCodec, &layout, None, &append_runtime);
    let append_codec = BinaryCodec::new(&append_mapper);
    let append_structure =
        append_codec.generate_structure(&quote!(Item), None, fields, Form::Value);
    let append_compact = RustSource::compact(&append_structure);

    assert!(append_compact.contains("fnencode_append("));
    assert!(append_compact.contains("WireWriter::start_append(output)"));
    assert!(append_compact.contains("Result<Self,test_wire_append::WireError>"));
    assert!(
        RustSource::compact(&writer_runtime.generate_uses())
            .contains("usetest_wire::{Wire,WireReader,WireWriter};")
    );
    assert!(
        RustSource::compact(&append_runtime.generate_uses())
            .contains("usetest_wire_append::{Wire,WireReader,WireWriter};")
    );
}

#[test]
fn should_generate_fields_initializers_and_owned_initializers_per_form() {
    let schema = SchemaFixture::parse("struct Item { first_name: string, count?: u32, id: u32 }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let fields = Support::struct_fields(&layout, "Item");
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);

    let initializers = RustSource::compact(
        &FieldsCodec::new(&mapper, fields, Form::Value).generate_initializers(),
    );

    assert_eq!(
        initializers,
        "first_name:field_first_name,count:field_count,id:field_id"
    );

    let owned_ref = RustSource::compact(
        &FieldsCodec::new(&mapper, fields, Form::Reference).generate_owned_initializers(
            Form::Reference,
            |field| {
                let name = syn::Ident::new(&field.name, proc_macro2::Span::call_site());

                quote!(self.#name)
            },
        ),
    );

    assert_eq!(
        owned_ref,
        "first_name:Cow::Owned(String::from(self.first_name)),count:self.count,id:self.id"
    );

    let owned_value = RustSource::compact(
        &FieldsCodec::new(&mapper, fields, Form::Value).generate_owned_initializers(
            Form::Value,
            |field| {
                let name = syn::Ident::new(&field.name, proc_macro2::Span::call_site());

                quote!(#name)
            },
        ),
    );

    assert_eq!(owned_value, "first_name:String::from(first_name),count,id");
}

#[test]
fn should_own_the_text_of_flattened_fields_in_messages() {
    let schema = SchemaFixture::parse(
        "struct Place { folder: string, name: string }
         struct Open { flatten place: Place }
         struct Move { flatten place: Place, reason: string }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);
    let fields = Support::struct_fields(&layout, "Move");

    assert!(!BinaryTypeMapper::has_borrowed_fields(
        Support::struct_fields(&layout, "Open")
    ));
    assert!(BinaryTypeMapper::has_borrowed_fields(fields));

    let read =
        RustSource::compact(&FieldsCodec::new(&mapper, fields, Form::Reference).generate_read());

    assert!(read.contains("letfield_place_folder:String="), "{read}");
    assert!(read.contains("letfield_place_name:String="), "{read}");
    assert!(read.contains("letfield_reason:Cow<'a,str>="), "{read}");
}
