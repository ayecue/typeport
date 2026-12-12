#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Current,
    Deprecation(String),
    Unavailable,
}
