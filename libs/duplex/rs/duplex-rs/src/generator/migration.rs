use duplex_protocol::{Definition, MigrationPlan, MigrationPlanError, Plan, Role};
use proc_macro2::TokenStream as TokenStream2;
use syn::Path;
use typedef_schema::MinorVersionTable;

use super::Generator;
use crate::BindingError;
use crate::migration::{MigrationBuilder, Side};

#[cfg(test)]
#[path = "tests/migration.rs"]
mod tests;

impl<'a> Generator<'a> {
    pub fn generate_migration(
        &self,
        older_versions: MinorVersionTable<'_, Definition>,
        older_path: &Path,
        newer_path: &Path,
    ) -> Result<TokenStream2, BindingError> {
        self.generate_migration_with_mode(older_versions, older_path, newer_path, false)
    }

    pub fn generate_migration_with_mode(
        &self,
        older_versions: MinorVersionTable<'_, Definition>,
        older_path: &Path,
        newer_path: &Path,
        manual: bool,
    ) -> Result<TokenStream2, BindingError> {
        Self::verify_import_majors(older_versions, self.major)?;

        let runtime = self.create_runtime();
        let newer_plan = Plan::new(self.major);
        let older_plan = Plan::new(older_versions);
        let (Some(older_side), Some(newer_side)) = (
            Side::new(&older_plan, older_path, self.imports, &runtime),
            Side::new(&newer_plan, newer_path, self.imports, &runtime),
        ) else {
            return Err(MigrationPlanError::NoProtocol.into());
        };
        let plan = if manual {
            MigrationPlan::new_manual(&older_plan, &newer_plan, self.major.migration())?
        } else {
            MigrationPlan::new(&older_plan, &newer_plan, self.major.migration())?
        };
        let migration =
            MigrationBuilder::new(plan, older_side, newer_side).with_imports(self.imports);

        runtime.declare_names(migration.list_declared_names());

        Ok(Self::generate_module(
            &runtime,
            Role::Provider,
            &migration.generate(),
        ))
    }

    fn verify_import_majors(
        older_versions: MinorVersionTable<'_, Definition>,
        newer_versions: MinorVersionTable<'_, Definition>,
    ) -> Result<(), BindingError> {
        let older_imports = older_versions.latest().definition.schema().imports();

        for import in newer_versions.latest().definition.schema().imports() {
            if let Some(older_import) = older_imports
                .iter()
                .find(|older_import| older_import.name == import.name)
                && older_import.version.major != import.version.major
            {
                return Err(BindingError::ImportMajors {
                    schema: import.name.clone(),
                    older: older_import.version,
                    newer: import.version,
                });
            }
        }

        Ok(())
    }
}
