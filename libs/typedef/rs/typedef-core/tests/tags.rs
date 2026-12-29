use std::collections::BTreeMap;

use typedef_core::{AsValueRef, Bytes, FieldMetadata, Fixed64, Metadata, Tag, TagValue, ValueRef};
use typedef_test_support::fixtures::declarations::LineLimits;
use typedef_test_support::fixtures::{HIDDEN, RANGE};

#[test]
fn should_find_a_tag_by_name() {
    let tags = [HIDDEN, RANGE];

    let tag = Tag::find(&tags, "range");

    assert_eq!(tag, Some(&RANGE));
    assert_eq!(Tag::find(&tags, "label"), None);
}

#[test]
fn should_find_the_first_field_with_a_tag() {
    let fields = [
        FieldMetadata {
            name: "name",
            tags: &[],
        },
        FieldMetadata {
            name: "secret",
            tags: &[HIDDEN],
        },
    ];

    let field = FieldMetadata::find_by_tag(&fields, "hidden");

    assert_eq!(field.map(|field| field.name), Some("secret"));
}

#[test]
fn should_convert_values_to_their_dynamic_form() {
    let fixed = Fixed64(7);
    let bytes = Bytes(vec![1, 2]);
    let text = Some("text".to_owned());
    let none = Option::<u8>::None;
    let list = vec![true];
    let record = BTreeMap::from([("a".to_owned(), 1_u8)]);

    let values = [
        fixed.as_value_ref(),
        bytes.as_value_ref(),
        text.as_value_ref(),
        none.as_value_ref(),
        list.as_value_ref(),
        record.as_value_ref(),
    ];

    assert_eq!(
        format!("{values:?}"),
        r#"[Integer(7), Bytes([1, 2]), Text("text"), Null, List([Bool(true)]), Record([("a", Integer(1))])]"#
    );
}

#[test]
fn should_read_typed_values_of_a_dynamic_value() {
    let values = [ValueRef::Text("north"), ValueRef::Integer(3)];

    assert_eq!(values.each_ref().map(ValueRef::text), [Some("north"), None]);
    assert_eq!(values.each_ref().map(ValueRef::integer), [None, Some(3)]);
}

#[test]
fn should_read_the_fields_of_a_struct_tag_value() {
    let field = FieldMetadata::find_by_tag(LineLimits::FIELDS, "scale").expect("a scaled field");
    let tag = Tag::find(field.tags, "scale").expect("the scale tag");

    assert_eq!(field.name, "text_per_line");
    assert_eq!(tag.field("units"), Some(TagValue::Integer(256)));
    assert_eq!(tag.field("per"), Some(TagValue::Integer(360)));
    assert_eq!(tag.field("step"), None);
    assert_eq!(RANGE.field("units"), None);
}
