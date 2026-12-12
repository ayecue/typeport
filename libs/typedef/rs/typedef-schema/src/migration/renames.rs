use std::collections::HashSet;

use super::{Rule, VersionMigration};
use crate::versions::VersionedDefinition;

pub(crate) struct MigrationApplier<'m> {
    migration: &'m VersionMigration,
}

impl<'m> MigrationApplier<'m> {
    pub(crate) fn new(migration: &'m VersionMigration) -> Self {
        Self { migration }
    }

    pub(crate) fn apply_renames<D: VersionedDefinition>(
        &self,
        definition: &mut D,
    ) -> Result<(), String> {
        let mut previous_names = HashSet::new();

        for rename in &self.migration.renames {
            let parent = rename.path.rsplit_once('.').map(|(parent, _)| parent);

            if !previous_names.insert((rename.kind, parent, rename.previous_name.as_str())) {
                return Err(format!(
                    "two items are renames of `{}`; an item converts to at most one item",
                    rename.previous_name
                ));
            }

            definition.set_previous_name(rename)?;
        }

        Ok(())
    }

    pub(crate) fn apply_fills<D: VersionedDefinition>(
        &self,
        definition: &mut D,
    ) -> Result<(), String> {
        for rule in &self.migration.up.rules {
            let Rule::Fill { path, source } = rule else {
                continue;
            };

            definition
                .find_field_mut(path)
                .ok_or_else(|| format!("the filled field `{path}` doesn't exist"))?
                .fill = Some(source.clone());
        }

        Ok(())
    }
}
