mod error;
mod migration;
mod names;
mod protocol;
mod runtime;
use duplex_protocol::{Definition, MigrationPlan, MigrationPlanError, Plan, Role, Status};
pub use error::BindingError;
use migration::{MigrationBuilder, Side};
use proc_macro2::TokenStream as TokenStream2;
use protocol::ProtocolBuilder;
use quote::quote;
use syn::Path;
use typecast_binary_layout_rs::{BinaryCodec, BinaryTypeMapper};
use typecast_binary_rs::Binary;
use typedef_rs::{ImportModuleTable, RuntimeImportTable, RuntimeItem, RustDeclarationBuilder};
use typedef_schema::{GENERATED_CODE_MARKER, MinorVersionTable};

use crate::runtime::DUPLEX_CORE;

pub struct Generator<'a> {
    major: MinorVersionTable<'a, Definition>,
    imports: &'a ImportModuleTable,
    core: Option<TokenStream2>,
}

impl<'a> Generator<'a> {
    #[must_use]
    pub fn new(major: MinorVersionTable<'a, Definition>, imports: &'a ImportModuleTable) -> Self {
        Self {
            major,
            imports,
            core: None,
        }
    }

    #[must_use]
    pub fn with_core(mut self, core: Option<&Path>) -> Self {
        self.core = core.map(|core| quote!(#core));

        self
    }

    pub fn generate_protocol(&self, role: Role) -> Result<TokenStream2, BindingError> {
        let plan = Plan::new(self.major);
        let latest_minor = self.major.latest();
        let Some(protocol) = &plan.protocol else {
            return Err(BindingError::NoProtocol(latest_minor.version));
        };

        if *latest_minor.definition.status() == Status::Unavailable {
            return Err(BindingError::Unavailable(latest_minor.version));
        }

        plan.verify_import_minors()?;

        let runtime = self.create_runtime();
        let type_mapper =
            BinaryTypeMapper::new(&Binary, &plan.layout, None, &runtime).with_imports(self.imports);
        let protocol_builder = ProtocolBuilder::new(
            protocol.select_role(role),
            &type_mapper,
            Self::list_declaration_names(&type_mapper),
        );

        let declarations = Self::generate_declarations(&type_mapper);
        let protocol = protocol_builder.generate();
        let patterns = type_mapper.validation().generate_pattern_tables();

        Ok(Self::generate_module(
            &runtime,
            if protocol_builder.has_borrowed_requests() || plan.layout.uses_utf16_le() {
                "GENERATED_CODE_0_6"
            } else {
                GENERATED_CODE_MARKER
            },
            &quote! {
                #declarations
                #protocol
                #patterns
            },
        ))
    }

    pub fn generate_migration(
        &self,
        older_versions: MinorVersionTable<'_, Definition>,
        older_path: &Path,
        newer_path: &Path,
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
        let plan = MigrationPlan::new(&older_plan, &newer_plan, self.major.migration())?;
        let migration =
            MigrationBuilder::new(plan, older_side, newer_side).with_imports(self.imports);

        runtime.declare_names(migration.list_declared_names());

        Ok(Self::generate_module(
            &runtime,
            if older_plan.layout.uses_utf16_le() || newer_plan.layout.uses_utf16_le() {
                typedef_schema::UTF16_LE_MARKER
            } else {
                GENERATED_CODE_MARKER
            },
            &migration.generate(),
        ))
    }

    fn create_runtime(&self) -> RuntimeImportTable {
        let runtime = RuntimeImportTable::new();

        match &self.core {
            Some(core) => runtime.with_root(DUPLEX_CORE, core.clone()),
            None => runtime,
        }
    }

    fn generate_module(
        runtime: &RuntimeImportTable,
        contract: &'static str,
        body: &TokenStream2,
    ) -> TokenStream2 {
        let marker = runtime.item(RuntimeItem::path(DUPLEX_CORE, "", contract));
        let marker = quote!(const _: () = #marker;);
        let uses = runtime.generate_uses();

        quote! {
            #uses
            #marker
            #body
        }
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

    fn list_declaration_names<'p>(types: &'p BinaryTypeMapper<'p>) -> Vec<String> {
        let codec = BinaryCodec::new(types);

        RustDeclarationBuilder::new(types.rust(), types.validation())
            .with_codec(&codec)
            .list_declared_names()
    }

    fn generate_declarations<'p>(types: &'p BinaryTypeMapper<'p>) -> TokenStream2 {
        let codec = BinaryCodec::new(types);

        RustDeclarationBuilder::new(types.rust(), types.validation())
            .with_codec(&codec)
            .generate_declarations()
    }
}
