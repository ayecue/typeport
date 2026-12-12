/// For an enumeration member, the text after `@json_name`, `@kebab_case` and `@lower_case`.
pub trait RecordKey {
    fn as_key(&self) -> &str;
}

impl RecordKey for String {
    fn as_key(&self) -> &str {
        self
    }
}

impl RecordKey for &str {
    fn as_key(&self) -> &str {
        self
    }
}
