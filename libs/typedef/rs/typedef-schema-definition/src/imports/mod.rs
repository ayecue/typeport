mod link;

pub(crate) use link::ImportLink;

use crate::error::DefinitionError;
use crate::model::{Import, Schema};
use crate::version::{AdditionTable, Version};

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedSchema {
    pub version: Version,
    pub schema: Schema,
    pub additions: AdditionTable,
}

pub trait ImportResolver {
    fn resolve(&mut self, import: &Import) -> Result<ImportedSchema, DefinitionError>;
}

pub(crate) struct NoImportResolver;

impl ImportResolver for NoImportResolver {
    fn resolve(&mut self, import: &Import) -> Result<ImportedSchema, DefinitionError> {
        Err(DefinitionError::new(
            import.span,
            format!(
                "no schema folder `{}` in an empty schema library",
                import.name
            ),
        ))
    }
}
