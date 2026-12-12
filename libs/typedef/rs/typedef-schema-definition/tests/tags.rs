use typedef_schema_definition::{Literal, Schema, Value};

use crate::support::{DECIMAL, expect_error, find_field_tag};

#[test]
fn should_read_a_struct_tag_value_given_by_field_names_with_the_defaults_of_the_others() {
    let schema = Schema::parse(DECIMAL).expect("the schema");
    let declaration = schema.find_declaration("Place").expect("Place");
    let angle = &schema.resolve_struct_fields(declaration)[0];

    assert_eq!(
        angle.tags.tags()[0].value,
        Some(Literal::Map(vec![
            (
                Literal::Name("units".to_owned()),
                Literal::Number("256".to_owned())
            ),
            (
                Literal::Name("per".to_owned()),
                Literal::Number("360".to_owned())
            ),
        ]))
    );
    assert_eq!(
        find_field_tag(&schema, "Place", "angle"),
        Some(Value::Struct(vec![
            ("units".to_owned(), Value::Integer(256)),
            ("per".to_owned(), Value::Integer(360)),
        ]))
    );
    assert_eq!(
        find_field_tag(&schema, "Place", "x"),
        Some(Value::Struct(vec![
            ("units".to_owned(), Value::Integer(256)),
            ("per".to_owned(), Value::Integer(1)),
        ]))
    );
}

#[test]
fn should_read_the_map_form_and_a_trailing_comma_of_a_struct_tag_value() {
    let schema = Schema::parse(
        &DECIMAL.replace("@decimal(units = 256)", "@decimal({ per: 2, units: 256 })"),
    )
    .expect("the schema");
    let argument_form =
        Schema::parse(&DECIMAL.replace("@decimal(units = 256)", "@decimal(units = 256,)"))
            .expect("the schema");

    assert_eq!(
        find_field_tag(&schema, "Place", "x"),
        Some(Value::Struct(vec![
            ("units".to_owned(), Value::Integer(256)),
            ("per".to_owned(), Value::Integer(2)),
        ]))
    );
    assert_eq!(
        find_field_tag(&argument_form, "Place", "x"),
        find_field_tag(&Schema::parse(DECIMAL).expect("the schema"), "Place", "x")
    );
}

#[test]
fn should_reject_unknown_missing_repeated_and_mistyped_fields_of_a_struct_tag_value() {
    let reject = |tag: &str| {
        expect_error(Schema::parse(
            &DECIMAL.replace("@decimal(units = 256)", tag),
        ))
    };

    assert_eq!(
        reject("@decimal(units = 256, scale = 2)"),
        "9:5: invalid value for the tag `decimal`: `Decimal` has no field `scale`"
    );
    assert_eq!(
        reject("@decimal(per = 2)"),
        "9:5: invalid value for the tag `decimal`: the field `units` of `Decimal` has no default, so it needs a value"
    );
    assert_eq!(
        reject("@decimal(units = 1, units = 2)"),
        "9:5: invalid value for the tag `decimal`: the key units appears twice"
    );
    assert_eq!(
        reject("@decimal(units = -1)"),
        "9:5: invalid value for the tag `decimal`: the number is outside the range of u32 (field `units`)"
    );
    assert_eq!(
        reject("@decimal(units = \"256\")"),
        "9:5: invalid value for the tag `decimal`: expected a value of type u32 (field `units`)"
    );
    assert_eq!(
        reject("@decimal(256)"),
        "9:5: invalid value for the tag `decimal`: expected a value of type Decimal"
    );
    assert_eq!(
        reject("@decimal(units 256)"),
        "9:20: expected `)`, found `256`"
    );
}

#[test]
fn should_reject_a_struct_tag_type_with_a_field_that_takes_no_literal() {
    assert_eq!(
        expect_error(Schema::parse(
            "struct Range { items: list<u32> }\nconst tag range: Range on field;"
        )),
        "2:1: the tag `range` has type Range, but tag values must be booleans, characters, strings, numbers, enumeration members or structs of them"
    );
}

#[test]
fn should_accept_the_defaults_of_a_struct_as_a_field_default_and_reject_field_values_there() {
    let schema = Schema::parse(&format!(
        "{DECIMAL}\nstruct Unit {{ per: u32 = 1 }}\nstruct S {{ unit: Unit = {{}} }}"
    ));

    assert!(schema.is_ok(), "{schema:?}");
    assert_eq!(
        expect_error(Schema::parse(&format!(
            "{DECIMAL}\nstruct S {{ decimal: Decimal = {{ units: 2 }} }}"
        ))),
        "13:12: invalid default for `decimal`: a default of `Decimal` is `{}`, the defaults of its fields; field values are written in tags only"
    );
}
