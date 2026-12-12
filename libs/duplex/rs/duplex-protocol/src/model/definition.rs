use typedef_schema::{DefinitionError, Schema, SchemaLibrary, Span, Version};

use super::{Protocol, Status};
use crate::constraints::ConstraintTable;
use crate::fingerprint::Fingerprint;
use crate::syntax::DefinitionParser;
use crate::versions::ProtocolAdditionTable;

#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    pub(crate) core: Option<CoreUse>,
    pub(crate) status: Status,
    pub(crate) version_statuses: Vec<(Version, Status)>,
    pub(crate) protocol: Option<Protocol>,
    pub(crate) schema: Schema,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreUse {
    pub version: Version,
    pub(crate) span: Span,
}

impl Definition {
    pub fn parse(source: &str) -> Result<Self, DefinitionError> {
        Self::parse_in(source, &mut SchemaLibrary::default())
    }

    pub fn parse_in(source: &str, library: &mut SchemaLibrary) -> Result<Self, DefinitionError> {
        let definition = DefinitionParser::new(source)?.parse(library)?;

        ConstraintTable::new(&definition).verify()?;

        Ok(definition)
    }

    #[must_use]
    pub fn core(&self) -> Option<Version> {
        self.core.map(|core| core.version)
    }

    #[must_use]
    pub fn status(&self) -> &Status {
        &self.status
    }

    #[must_use]
    pub fn version_statuses(&self) -> &[(Version, Status)] {
        &self.version_statuses
    }

    #[must_use]
    pub fn protocol(&self) -> Option<&Protocol> {
        self.protocol.as_ref()
    }

    #[must_use]
    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    #[must_use]
    pub fn has_imported_types(&self) -> bool {
        self.schema
            .types()
            .iter()
            .any(|declaration| declaration.origin.is_some())
            || self
                .schema
                .constants()
                .iter()
                .any(|constant| constant.origin.is_some())
    }

    #[must_use]
    pub fn fingerprint(&self) -> u32 {
        Fingerprint::hash_definition(self, &ProtocolAdditionTable::default())
    }
}
