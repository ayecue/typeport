use std::collections::BTreeMap;

use super::ResponseSection;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MigrationResponseTable {
    values: BTreeMap<(ResponseSection, String), String>,
}

impl MigrationResponseTable {
    pub fn insert(
        &mut self,
        section: ResponseSection,
        key: impl Into<String>,
        value: impl Into<String>,
    ) {
        self.values.insert((section, key.into()), value.into());
    }

    #[must_use]
    pub fn find(&self, section: ResponseSection, key: &str) -> Option<&str> {
        self.values
            .get(&(section, key.to_owned()))
            .map(String::as_str)
    }
}
