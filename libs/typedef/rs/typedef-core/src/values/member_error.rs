#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{text}` isn't a member of `{enumeration}`")]
pub struct MemberTextError {
    text: String,
    enumeration: &'static str,
}

impl MemberTextError {
    #[must_use]
    pub fn new(text: impl Into<String>, enumeration: &'static str) -> Self {
        Self {
            text: text.into(),
            enumeration,
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn enumeration(&self) -> &'static str {
        self.enumeration
    }
}
