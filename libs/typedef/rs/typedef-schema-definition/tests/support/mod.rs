use typedef_schema_definition::{DefinitionError, Schema, Value};

pub const SETTINGS: &str = r#"
/// Message severity.
enum Level {
    Warning,
    Error,
}

const MAX_CHARS: u32 = 160000;

tag hint: string on field, member;

/// Settings of a tool.
struct Settings {
    /// The name shown to users.
    @hint("a short name")
    name: string = "tool",
    max_chars: u32(1..=160000) = MAX_CHARS,
    level?: Level,
    tags: record<list<string>>,
}

union Output {
    Text(string),
    File { path: string, append: bool = false },
    Nothing,
}
"#;

pub const PEOPLE: &str = r#"
struct Name { text: string(1..=8, match "[a-z]+") }
struct Person { name: Name, age: u8 }
struct Flags { on: bool }
union Owner { Person(Person), Nobody }
"#;

pub fn expect_error<T: std::fmt::Debug>(result: Result<T, DefinitionError>) -> String {
    result.expect_err("the schema is invalid").to_string()
}

pub const DECIMAL: &str = r"
struct Decimal { units: u32, per: u32 = 1 }

const tag decimal: Decimal on field;

struct Place {
    @decimal(units = 256, per = 360)
    angle: i32,
    @decimal(units = 256)
    x: i32,
}
";

pub fn find_field_tag(schema: &Schema, owner: &str, field: &str) -> Option<Value> {
    let declaration = schema.find_declaration(owner)?;
    let field = schema
        .resolve_struct_fields(declaration)
        .into_iter()
        .find(|candidate| candidate.name == field)?;

    schema.resolve_tag_value(field.tags.tags().first()?)
}
