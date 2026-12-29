use std::path::Path;

use typedef_schema::{MigrationResponseTable, ResponseSection};

use crate::CommandError;

/// `[rename]`, `[up]` and `[down]` tables keyed by item path, such as `[rename] "World.port" = "daemon_port"`.
#[derive(Debug, Clone, Default)]
pub struct ResponseFile {
    responses: MigrationResponseTable,
}

impl ResponseFile {
    pub fn read(file: &Path) -> Result<Self, CommandError> {
        let error = |reason: String| CommandError::new(format!("{}: {reason}", file.display()));
        let text = std::fs::read_to_string(file).map_err(|source| error(source.to_string()))?;
        let table: toml::Table = text
            .parse()
            .map_err(|source: toml::de::Error| error(source.to_string()))?;
        let mut responses = MigrationResponseTable::default();

        for (section_name, entries) in table {
            let section = ResponseSection::from_keyword(&section_name).ok_or_else(|| {
                error(format!(
                    "`{section_name}` is none of the tables `rename`, `up` and `down`"
                ))
            })?;
            let entries = entries
                .as_table()
                .ok_or_else(|| error(format!("`{section_name}` is not a table")))?;

            for (key, value) in entries {
                let value = value
                    .as_str()
                    .ok_or_else(|| error(format!("the response to `{key}` is not a string")))?;

                responses.insert(section, key.clone(), value);
            }
        }

        Ok(Self { responses })
    }

    #[must_use]
    pub fn into_responses(self) -> MigrationResponseTable {
        self.responses
    }

    /// Marks both `up` and `down` conversions as `manual`, skipping interactive field questions.
    pub fn set_manual(&mut self) {
        self.responses
            .insert(ResponseSection::Up, "conversion", "manual");
        self.responses
            .insert(ResponseSection::Down, "conversion", "manual");
    }
}
