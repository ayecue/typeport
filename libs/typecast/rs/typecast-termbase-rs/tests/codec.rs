use typecast_termbase_layout::TermbaseLayout;
use typecast_termbase_rs::TermbaseCodec;
use typedef_rs::{RuntimeImportTable, RustCodec, RustTypeMapper};
use typedef_schema::{AdditionTable, MigrationSurvey, Schema};
use typedef_test_support::SchemaFixture;

use crate::support::Support;

#[test]
fn should_list_runtime_crates_and_use_wildcard_parameters_for_empty_structs() {
    let schema = SchemaFixture::parse("struct Empty {}");
    let additions = AdditionTable::EMPTY;
    let layout = TermbaseLayout::new(&schema, &additions).expect("layout builds");
    let runtime = RuntimeImportTable::new();
    let mapper = RustTypeMapper::new(&schema, None, &runtime);
    let codec = TermbaseCodec::new(&layout, &mapper);

    assert_eq!(
        codec.list_runtime_crates(),
        ["typecast_core", "typecast_termbase"]
    );

    let text = Support::render_type(&schema, &additions, "Empty");

    assert!(
        text.contains("implEncode<Termbase>forEmpty{fnencode(&self,_:&mutTermbaseWriter)"),
        "{text}"
    );
    assert!(
        text.contains("implDecode<Termbase>forEmpty{fndecode(_:&mutTermbaseReader<'_>)"),
        "{text}"
    );
    assert!(text.contains("Ok(Self{})"), "{text}");
}

#[test]
fn should_encode_and_decode_fields_with_unit_lists_minor_gates_and_fill_forms() {
    let mut schema = SchemaFixture::parse(
        "const tag unit_list on field;\nenum Mode { Low, High }\nstruct Sample { base: u32, label: string, mode: Mode, @unit_list codes: list<u16>, via_copy_num: u32, via_copy_str: string, via_const: u32, via_map: u32 }",
    );
    let mut additions = AdditionTable::default();

    let fills = [
        ("via_copy_num", "copy base", "u32", "field_base"),
        (
            "via_copy_str",
            "copy label",
            "String",
            "field_label.clone()",
        ),
        ("via_const", "constant 9", "u32", "9"),
        (
            "via_map",
            "map mode Low=10,High=20",
            "u32",
            "matchfield_mode{Mode::Low=>10,Mode::High=>20,}",
        ),
    ];

    for (name, response, _, _) in fills {
        let fill = MigrationSurvey::<Schema>::parse_fill(response).expect("a fill");

        SchemaFixture::set_fill(&mut schema, "Sample", name, fill);
        additions.set_field(SchemaFixture::field(&schema, "Sample", name).id, 1);
    }

    let text = Support::render_type(&schema, &additions, "Sample");

    assert!(text.contains("writer.write_units(&self.codes)?;"), "{text}");
    assert!(
        text.contains("letfield_codes:Vec<u16>=reader.read_units()?;"),
        "{text}"
    );
    assert_eq!(
        text.matches("ifwriter.minor()").count(),
        fills.len(),
        "{text}"
    );
    assert_eq!(
        text.matches("ifreader.minor()").count(),
        fills.len(),
        "{text}"
    );
    for (name, _, ty, fallback) in fills {
        let write =
            format!("ifwriter.minor()>=1{{Encode::<Termbase>::encode(&self.{name},writer)?;}}");
        let read = format!(
            "letfield_{name}:{ty}=ifreader.minor()>=1{{reader.enter_field(\"{name}\");\
             letvalue=Decode::<Termbase>::decode(reader)?;reader.exit();value}}else{{{fallback}}};"
        );

        assert!(text.contains(&write), "missing {write} in {text}");
        assert!(text.contains(&read), "missing {read} in {text}");
    }
}

#[test]
fn should_generate_union_patterns_guards_unknown_variant_and_variant_error_mapping() {
    let schema = SchemaFixture::parse(
        "union Message { Ping, Reply { code: u32, body: string }, Pong { pong_id: u64 } }",
    );
    let mut additions = AdditionTable::default();

    additions.set_variant(SchemaFixture::variant_id(&schema, "Message", "Pong"), 3);

    let text = Support::render_type(&schema, &additions, "Message");

    assert_eq!(text.matches("writer.minor()").count(), 1, "{text}");
    for branch in [
        "Self::Ping=>{writer.write_integer(0);}",
        "Self::Reply{code:field_code,body:field_body}=>{writer.write_integer(1);Encode::<Termbase>::encode(field_code,writer)?;Encode::<Termbase>::encode(field_body,writer)?;}",
        "Self::Pong{pong_id:field_pong_id}=>{ifwriter.minor()<3{returnErr(writer.create_unavailable_error(\"Message.Pong\",3));}writer.write_integer(2);Encode::<Termbase>::encode(field_pong_id,writer)?;}",
        "matchindex{0=>{Self::Ping}",
        "1=>{reader.enter_field(\"code\");",
        "Self::Reply{code:field_code,body:field_body}}2=>{reader.enter_field(\"pong_id\");",
        "Self::Pong{pong_id:field_pong_id}}index=>",
    ] {
        assert!(text.contains(branch), "missing {branch} in {text}");
    }

    assert!(
        text.contains("DecodeFailure::UnknownVariant{index,name:\"Message\"}"),
        "{text}"
    );
    assert!(
        text.contains("read().map_err(|error|error.with_variant(index))"),
        "{text}"
    );
}

#[test]
fn should_generate_enumeration_try_from_and_only_later_member_guards() {
    let schema = SchemaFixture::parse("enum Status { Ready, Running, Stopped }");
    let mut additions = AdditionTable::default();

    additions.set_member(SchemaFixture::member_id(&schema, "Status", "Stopped"), 2);

    let text = Support::render_type(&schema, &additions, "Status");

    assert_eq!(text.matches("writer.minor()").count(), 1, "{text}");
    assert!(
        text.contains("if*self==Self::Stopped&&writer.minor()<2{returnErr(writer.create_unavailable_error(\"Status.Stopped\",2));}writer.write_integer(u32::from(*self));"),
        "{text}"
    );
    assert!(
        text.contains("Self::try_from(value).map_err(|value|reader.create_error(format_args!(\"is {value}, not a member of `Status`\")))"),
        "{text}"
    );
}
