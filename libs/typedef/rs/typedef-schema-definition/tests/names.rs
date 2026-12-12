use typedef_schema_definition::Name;

#[test]
fn should_write_a_pascal_name_in_each_case() {
    let name = Name::from_pascal("MaxChars");

    assert_eq!(
        [name.to_pascal(), name.to_camel(), name.to_snake()],
        ["MaxChars", "maxChars", "max_chars"]
    );
}

#[test]
fn should_read_snake_names_and_add_words() {
    let name = Name::from_snake("strict_mode")
        .with_prefix("on")
        .with_suffix("Changed")
        .extend_pascal("ResponseEnd");

    assert_eq!(name.to_camel(), "onStrictModeChangedResponseEnd");
}
