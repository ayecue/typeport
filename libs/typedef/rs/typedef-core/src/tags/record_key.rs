/// For an enumeration member, the text after `@json_name`, `@kebab_case` and `@lower_case`.
pub trait RecordKey {
    fn as_key(&self) -> &str;

    /// Strings are available at every minor.
    fn key_minor(&self) -> u16 {
        0
    }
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
