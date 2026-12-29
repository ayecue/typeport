use typedef_schema_definition::Schema;

#[test]
fn should_invalidate_type_index_after_renaming_declaration_mut() {
    let mut schema = Schema::parse("struct Alpha { value: u32 }").expect("valid schema");

    assert!(schema.find_declaration("Alpha").is_some());
    schema
        .find_declaration_mut("Alpha")
        .expect("Alpha exists")
        .name = "Beta".to_owned();

    let cloned = schema.clone();

    assert_eq!(schema, cloned);
    assert!(schema.find_declaration("Alpha").is_none());
    assert!(schema.find_declaration("Beta").is_some());
    assert_eq!(
        schema.find_declaration("Beta"),
        cloned.find_declaration("Beta")
    );
}
