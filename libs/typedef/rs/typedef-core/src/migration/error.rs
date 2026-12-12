#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the other major can't represent the value: {description}")]
pub struct MigrationError {
    description: String,
}

impl MigrationError {
    #[must_use]
    pub fn new(description: impl Into<String>) -> Self {
        Self {
            description: description.into(),
        }
    }

    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }
}
