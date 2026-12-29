use std::collections::BTreeMap;

use super::AdditionTable;
use crate::model::{Schema, TypeRef};

/// Generated code encodes imported types at the imported minor, which defines their layout.
pub struct ImportMinorTable<'s> {
    schema: &'s Schema,
    minors: BTreeMap<&'s str, Vec<u16>>,
}

impl<'s> ImportMinorTable<'s> {
    #[must_use]
    pub fn new(schema: &'s Schema, additions: &AdditionTable) -> Self {
        let mut minors = BTreeMap::new();

        for declaration in schema.types() {
            if let Some(origin) = &declaration.origin {
                minors
                    .entry(origin.schema.as_str())
                    .or_insert_with(|| additions.resolve_import_minors(origin));
            }
        }

        minors.retain(|_, mapping| {
            mapping
                .iter()
                .enumerate()
                .any(|(minor, imported_minor)| usize::from(*imported_minor) != minor)
        });

        Self { schema, minors }
    }

    /// Panics when `ty` refers to two such schemas, which generated code can't write at one minor.
    #[must_use]
    pub fn find<'t>(&'t self, ty: &'t TypeRef) -> Option<&'t [u16]> {
        if self.minors.is_empty() {
            return None;
        }

        let origins = self.schema.find_type_origins(ty);
        let mut minors = origins
            .keys()
            .filter_map(|name| self.minors.get(name).map(|minors| (*name, minors)));
        let (name, first) = minors.next()?;

        if let Some((other, _)) = minors.next() {
            panic!(
                "a type refers to types of the schemas `{name}` and `{other}`, which the definition imports at minors that differ from its own; declare a struct for each schema"
            );
        }

        Some(first)
    }
}
