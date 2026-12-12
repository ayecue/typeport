use std::path::Path;

use crate::GenerationError;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FolderName {
    name: String,
}

impl FolderName {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    pub fn from_folder(folder: &Path) -> Result<Self, GenerationError> {
        folder
            .file_name()
            .and_then(|name| name.to_str())
            .map(Self::new)
            .ok_or_else(|| GenerationError::reject_folder(folder, "the folder has no name"))
    }

    /// `use ruler_marks;` names the folder `ruler-marks`.
    #[must_use]
    pub fn from_import(name: &str) -> Self {
        Self::new(name.replace('_', "-"))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn to_pascal(&self) -> String {
        self.name
            .split(['-', '_'])
            .map(|word| {
                let mut chars = word.chars();

                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            })
            .collect()
    }

    #[must_use]
    pub fn to_snake(&self) -> String {
        self.name.replace('-', "_")
    }

    /// Replaces `{name}` with the name, `{Name}` with its `PascalCase` and `{snake}` with its `snake_case`.
    #[must_use]
    pub fn fill(&self, template: &str) -> String {
        template
            .replace("{Name}", &self.to_pascal())
            .replace("{name}", &self.name)
            .replace("{snake}", &self.to_snake())
    }
}
