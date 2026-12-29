use typedef_schema_definition::{RequirementTable, Schema, TypeRef};

use crate::support::PEOPLE;

#[test]
fn should_require_types_with_a_requirement_directly_or_through_other_types() {
    let schema = Schema::parse(PEOPLE).unwrap();
    let requirements = RequirementTable::new(&schema);

    let requires = ["Name", "Person", "Flags", "Owner"].map(|name| {
        requirements.requires(&schema.resolve_shape(&TypeRef::Declaration(name.to_owned())))
    });

    assert_eq!(requires, [true, true, false, true]);
}

#[test]
fn should_propagate_validation_through_parents_and_recursive_collections() {
    let schema = Schema::parse(
        r#"
        struct Derived extends Base { active: bool }
        struct Base { entries: record<list<Entry>> }
        union Entry { More(list<Base>), Name(Name) }
        struct Free { children: list<Free> }
        struct Name { text: string(match "[a-z]+") }
    "#,
    )
    .unwrap();
    let requirements = RequirementTable::new(&schema);
    let requires = ["Derived", "Base", "Entry", "Free", "Name"].map(|name| {
        requirements.requires(&schema.resolve_shape(&TypeRef::Declaration(name.to_owned())))
    });

    assert_eq!(requires, [true, true, true, false, true]);
    assert_eq!(requirements.patterns(), ["[a-z]+"]);
}

#[test]
fn should_list_patterns_once_in_order_with_those_added_after() {
    let schema = Schema::parse(PEOPLE).unwrap();
    let additional_schema = Schema::parse(
        r#"struct Code { code: string(match "[0-9]+"), name: string(match "[a-z]+") }"#,
    )
    .unwrap();
    let mut requirements = RequirementTable::new(&schema);

    for declaration in additional_schema.types() {
        let typedef_schema_definition::TypeKind::Struct { fields, .. } = &declaration.kind else {
            panic!("`Code` is a struct");
        };

        for field in fields {
            requirements.add_patterns_of(&field.ty);
        }
    }

    assert_eq!(requirements.patterns(), ["[a-z]+", "[0-9]+"]);
    assert_eq!(requirements.find_pattern_index("[0-9]+"), Some(1));
}
