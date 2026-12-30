mod conversion;
mod cow_placement;
mod methods;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Ident, Path};
use typedef_schema::{Direction, Name, TypeMigration};

use crate::imports::ImportModuleTable;
use crate::runtime::{RuntimeImportTable, TYPEDEF_MIGRATION_ERROR};
use crate::type_mapper::RustTypeMapper;

pub struct RustMigrationBuilder<'s> {
    migration: &'s TypeMigration<'s>,
    older: RustTypeMapper<'s>,
    newer: RustTypeMapper<'s>,
    runtime: &'s RuntimeImportTable,
}

impl<'s> RustMigrationBuilder<'s> {
    #[must_use]
    pub fn new(
        migration: &'s TypeMigration<'s>,
        older: &'s Path,
        newer: &'s Path,
        runtime: &'s RuntimeImportTable,
    ) -> Self {
        Self {
            migration,
            older: RustTypeMapper::new(migration.older(), Some(older), runtime),
            newer: RustTypeMapper::new(migration.newer(), Some(newer), runtime),
            runtime,
        }
    }

    #[must_use]
    pub fn migration(&self) -> &'s TypeMigration<'s> {
        self.migration
    }

    #[must_use]
    pub fn with_imports(mut self, imports: &'s ImportModuleTable) -> Self {
        self.older = self.older.with_imports(imports);
        self.newer = self.newer.with_imports(imports);

        self
    }

    #[must_use]
    pub fn resolve_source_types(&self, direction: Direction) -> &RustTypeMapper<'s> {
        if direction.is_from_newer() {
            &self.newer
        } else {
            &self.older
        }
    }

    #[must_use]
    pub fn resolve_target_types(&self, direction: Direction) -> &RustTypeMapper<'s> {
        self.resolve_source_types(direction.reverse())
    }

    #[must_use]
    pub fn to_method_ident(direction: Direction, newer: &str) -> Ident {
        format_ident!(
            "{}_{}",
            direction.prefix(),
            Name::from_pascal(newer).to_snake()
        )
    }

    #[must_use]
    pub fn to_field_method_ident(
        direction: Direction,
        parent_path: &str,
        field_name: &str,
    ) -> Ident {
        let mut parts = vec![direction.prefix().to_owned()];

        for segment in parent_path.split('.') {
            parts.push(Name::from_pascal(segment).to_snake());
        }

        parts.push(Name::from_snake(field_name).to_snake());

        format_ident!("{}", parts.join("_"))
    }

    #[must_use]
    pub fn generate_trait(&self, ident: &Ident, directions: &[Direction]) -> TokenStream {
        let methods = directions.iter().flat_map(|&direction| {
            self.generate_methods(&self.migration.resolve_all_conversions(direction))
        });

        quote! {
            pub trait #ident {
                #(#methods)*
            }
        }
    }

    #[must_use]
    pub fn generate_error_type(&self) -> TokenStream {
        let typedef_migration_error = self.runtime.item(TYPEDEF_MIGRATION_ERROR);

        quote!(#typedef_migration_error)
    }
}
