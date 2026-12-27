use syn::Item;

use crate::support::{SETTINGS, declare, find_impl_type, format_item, list_item_names};

#[test]
fn should_declare_the_runtime_marker_and_constants_then_each_type_followed_by_its_codec_items() {
    let names = list_item_names(&declare(SETTINGS));

    assert_eq!(
        names,
        [
            "const _",
            "const MAX_CHARS",
            "enum Level",
            "impl From for u32",
            "impl TryFrom for Level",
            "impl Validatable for Level",
            "impl Metadata for Level",
            "impl RecordKey for Level",
            "impl FromStr for Level",
            "impl AsValueRef for Level",
            "struct LevelCodec",
            "struct Settings",
            "impl Validatable for Settings",
            "impl Default for Settings",
            "impl Metadata for Settings",
            "impl FieldAccess for Settings",
            "impl AsValueRef for Settings",
            "struct SettingsCodec",
            "struct Point",
            "impl Validatable for Point",
            "impl Metadata for Point",
            "impl FieldAccess for Point",
            "impl AsValueRef for Point",
            "struct PointCodec",
            "struct Measure",
            "impl Validatable for Measure",
            "impl Default for Measure",
            "impl Metadata for Measure",
            "impl FieldAccess for Measure",
            "impl AsValueRef for Measure",
            "struct MeasureCodec",
            "enum Output",
            "impl Validatable for Output",
            "impl Metadata for Output",
            "impl AsValueRef for Output",
            "struct OutputCodec",
        ]
    );
}

#[test]
fn should_derive_copy_and_eq_only_where_every_field_has_them() {
    let items = declare(SETTINGS);
    let derives = |name: &str| {
        let text = format_item(
            &items,
            |item| matches!(item, Item::Struct(structure) if structure.ident == name),
        );

        ["Copy", "Eq", "Hash"].map(|derive| text.contains(&format!(" {derive}")))
    };

    assert_eq!(derives("Point"), [true, true, true]);
    assert_eq!(derives("Settings"), [false, true, true]);
    assert_eq!(derives("Measure"), [true, false, false]);
}

#[test]
fn should_propagate_copy_and_eq_independently_through_recursive_types() {
    use typedef_rs::{DeriveSet, RuntimeImportTable, RustTypeMapper};
    use typedef_schema::{Schema, TypeShape};

    let schema = Schema::parse(
        "struct A { nodes: list<B>, score: f64 }
         union B { More { entries: record<A> }, End }
         struct C { children: list<C> }
         struct D { value: f32 }
         struct E extends D { label: string }",
    )
    .unwrap();
    let runtime = RuntimeImportTable::new();
    let mapper = RustTypeMapper::new(&schema, None, &runtime);

    for (shape, expected) in [
        (TypeShape::Union("B"), DeriveSet::NONE),
        (TypeShape::Struct("A"), DeriveSet::NONE),
        (TypeShape::Struct("C"), DeriveSet::ALL.without_copy()),
        (
            TypeShape::Struct("D"),
            DeriveSet {
                copy: true,
                eq: false,
            },
        ),
        (TypeShape::Struct("E"), DeriveSet::NONE),
        (TypeShape::Struct("Unknown"), DeriveSet::NONE),
    ] {
        assert_eq!(mapper.resolve_derives(&shape), expected, "{shape:?}");
    }
}

#[test]
fn should_default_fields_to_their_defaults_and_optional_fields_to_none() {
    let items = declare(SETTINGS);
    let default = format_item(&items, |item| {
        find_impl_type(item, "Default").as_deref() == Some("Settings")
    });

    assert!(default.contains("name : \"tool\" . into ()"));
    assert!(default.contains("max_chars : 160000"));
    assert!(default.contains("level : None"));
}

#[test]
fn should_number_enumeration_members_with_their_values() {
    let items = declare(SETTINGS);
    let level = format_item(
        &items,
        |item| matches!(item, Item::Enum(enumeration) if enumeration.ident == "Level"),
    );

    assert!(level.contains("Warning = 1"));
    assert!(level.contains("Error = 4"));
}

#[test]
fn should_number_enumeration_members_by_position_without_values() {
    let items = declare("enum Side { Left, Right }");
    let side = format_item(
        &items,
        |item| matches!(item, Item::Enum(enumeration) if enumeration.ident == "Side"),
    );

    assert!(side.contains("Left = 0"));
    assert!(side.contains("Right = 1"));
}

#[test]
fn should_validate_fields_with_requirements_at_their_positions() {
    let items = declare(SETTINGS);
    let settings = format_item(&items, |item| {
        find_impl_type(item, "Validatable").as_deref() == Some("Settings")
    });
    let output = format_item(&items, |item| {
        find_impl_type(item, "Validatable").as_deref() == Some("Output")
    });

    assert!(settings.contains("error . prepend_position (0)"));
    assert!(settings.contains("error . prepend_position (1)"));
    assert!(!settings.contains("prepend_position (2)"));
    assert!(output.contains("__TYPEDEF_PATTERN_0"));
    assert!(
        output.contains("Self :: File { .. } | Self :: Nothing => { }"),
        "{output}"
    );
}

#[test]
fn should_derive_default_for_a_struct_without_fields() {
    let items = declare("struct Empty {}\nstruct Wrapper { value: Empty = {} }\nstruct Self {}");
    let empty = format_item(
        &items,
        |item| matches!(item, Item::Struct(structure) if structure.ident == "Empty"),
    );

    assert!(empty.contains(", Default)"), "{empty}");
    assert!(list_item_names(&items).contains(&"struct Self_".to_owned()));
}
