mod declarations;
mod fields;
mod names;
mod overlays;
mod requirements;
mod self_containment;
mod tags;
mod types;
mod values;

use std::collections::HashMap;

pub use names::{NameCase, NameTable, ReservedName};

use crate::error::DefinitionError;
use crate::model::{Schema, TypeDeclaration};

pub struct SchemaCheck<'a> {
    schema: &'a Schema,
    types: HashMap<&'a str, &'a TypeDeclaration>,
}

impl<'a> SchemaCheck<'a> {
    #[must_use]
    pub fn new(schema: &'a Schema) -> Self {
        Self {
            schema,
            types: schema
                .types
                .iter()
                .map(|declaration| (declaration.name.as_str(), declaration))
                .collect(),
        }
    }

    pub fn verify(&self) -> Result<(), DefinitionError> {
        self.verify_with(&mut NameTable::default())
    }

    pub fn verify_with(&self, names: &mut NameTable) -> Result<(), DefinitionError> {
        self.verify_names(names)?;
        self.verify_constants()?;
        self.verify_tags()?;
        for declaration in &self.schema.types {
            self.verify_parent(declaration)?;
        }

        for declaration in &self.schema.types {
            self.verify_declaration(declaration)?;
        }

        for declaration in &self.schema.types {
            self.verify_self_containment(declaration, &mut Vec::new())?;
        }

        self.verify_overlays()
    }
}
