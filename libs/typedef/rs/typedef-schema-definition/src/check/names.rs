use std::collections::HashSet;
use std::fmt::{self, Display, Formatter};

use super::SchemaCheck;
use crate::error::DefinitionError;
use crate::model::{Import, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCase {
    Pascal,
    Snake,
    CapitalizedSnake,
}

impl Display for NameCase {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Pascal => "PascalCase",
            Self::Snake => "snake_case",
            Self::CapitalizedSnake => "CAPITALIZED_SNAKE_CASE",
        })
    }
}

impl NameCase {
    #[must_use]
    pub fn matches(self, name: &str) -> bool {
        let name = Import::strip_alias(name);

        match self {
            Self::Pascal => {
                name.starts_with(|char: char| char.is_ascii_uppercase())
                    && name.chars().all(|char| char.is_ascii_alphanumeric())
            }
            Self::Snake => {
                name.starts_with(|char: char| char.is_ascii_lowercase())
                    && name.chars().all(|char| {
                        char.is_ascii_lowercase() || char.is_ascii_digit() || char == '_'
                    })
            }
            Self::CapitalizedSnake => {
                name.starts_with(|char: char| char.is_ascii_uppercase())
                    && name.chars().all(|char| {
                        char.is_ascii_uppercase() || char.is_ascii_digit() || char == '_'
                    })
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReservedName {
    pub name: &'static str,
    pub role: &'static str,
}

#[derive(Debug, Default)]
pub struct NameTable {
    names: HashSet<String>,
    reserved_names: &'static [ReservedName],
}

impl NameTable {
    #[must_use]
    pub fn with_reserved_names(reserved_names: &'static [ReservedName]) -> Self {
        Self {
            names: HashSet::new(),
            reserved_names,
        }
    }

    pub fn declare(&mut self, name: &str, span: Span) -> Result<(), DefinitionError> {
        if !NameCase::Pascal.matches(name) {
            return Err(DefinitionError::new(
                span,
                format!("the name `{name}` must be PascalCase"),
            ));
        }

        if let Some(reserved_name) = self
            .reserved_names
            .iter()
            .find(|reserved_name| reserved_name.name == name)
        {
            return Err(DefinitionError::new(
                span,
                format!("the name `{name}` is reserved as {}", reserved_name.role),
            ));
        }

        if !self.names.insert(name.to_owned()) {
            return Err(DefinitionError::new(
                span,
                format!("`{name}` is declared twice"),
            ));
        }

        Ok(())
    }
}

impl SchemaCheck<'_> {
    pub(super) fn verify_names(&self, names: &mut NameTable) -> Result<(), DefinitionError> {
        for declaration in &self.schema.types {
            names.declare(&declaration.name, declaration.span)?;
        }

        Ok(())
    }

    pub(super) fn verify_member_name<'n>(
        names: &mut HashSet<&'n str>,
        name: &'n str,
        span: Span,
    ) -> Result<(), DefinitionError> {
        if !NameCase::Pascal.matches(name) {
            return Err(DefinitionError::new(
                span,
                format!("the name `{name}` must be PascalCase"),
            ));
        }

        if !names.insert(name) {
            return Err(DefinitionError::new(
                span,
                format!("`{name}` is declared twice"),
            ));
        }

        Ok(())
    }
}
