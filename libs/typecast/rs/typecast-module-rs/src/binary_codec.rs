use proc_macro2::TokenStream;
use quote::quote;
use syn::Path;
use typecast_binary_layout::BinaryLayout;
use typecast_binary_layout_rs::{BinaryTypeMapper, StandaloneBinaryCodec};
use typecast_binary_rs::Binary;
use typedef_rs::runtime::TYPEDEF_CORE;
use typedef_rs::{ImportModuleTable, RuntimeImportTable, RuntimeItem};
use typedef_schema::{AdditionTable, GENERATED_CODE_MARKER, Schema};

use crate::ModuleError;

pub struct RustBinaryCodecModule<'a> {
    schema: &'a Schema,
    additions: &'a AdditionTable,
    type_module: &'a Path,
    encoding_revision: Option<u32>,
    imports: Option<&'a ImportModuleTable>,
}

impl<'a> RustBinaryCodecModule<'a> {
    #[must_use]
    pub fn new(schema: &'a Schema, additions: &'a AdditionTable, type_module: &'a Path) -> Self {
        Self {
            schema,
            additions,
            type_module,
            encoding_revision: None,
            imports: None,
        }
    }

    #[must_use]
    pub fn with_encoding_revision(mut self, encoding_revision: u32) -> Self {
        self.encoding_revision = Some(encoding_revision);

        self
    }

    #[must_use]
    pub fn with_imports(mut self, imports: &'a ImportModuleTable) -> Self {
        self.imports = Some(imports);

        self
    }

    /// Fails when the binary codec lacks the encoding revision.
    pub fn generate(&self) -> Result<TokenStream, ModuleError> {
        let runtime = RuntimeImportTable::new();
        let layout = BinaryLayout::at_revision(
            self.schema,
            self.additions,
            self.encoding_revision.unwrap_or(BinaryLayout::REVISION),
        )?;
        let mut types = BinaryTypeMapper::new(&Binary, &layout, Some(self.type_module), &runtime)
            .with_codec_structs();

        if let Some(imports) = self.imports {
            types = types.with_imports(imports);
        }

        let codec = StandaloneBinaryCodec::new(&types);

        runtime.declare_names(codec.list_declared_names());

        let markers = Self::generate_runtime_markers(&codec, &runtime);
        let items = codec.generate_module_items();
        let patterns = types.validation().generate_pattern_tables();
        let uses = runtime.generate_uses();

        Ok(quote! {
            #uses
            #markers
            #items
            #patterns
        })
    }

    fn generate_runtime_markers(
        codec: &StandaloneBinaryCodec<'_>,
        runtime: &RuntimeImportTable,
    ) -> TokenStream {
        let mut crates = vec![TYPEDEF_CORE];

        for krate in codec.list_runtime_crates() {
            if !crates.contains(&krate) {
                crates.push(krate);
            }
        }

        let markers = crates.into_iter().map(|krate| {
            let marker = codec.runtime_marker(krate).unwrap_or(GENERATED_CODE_MARKER);

            runtime.item(RuntimeItem::path(krate, "", marker))
        });

        quote! {
            #(const _: () = #markers;)*
        }
    }
}
