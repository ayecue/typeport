mod binary_codec;

pub use binary_codec::RustBinaryCodecModule;
use proc_macro2::TokenStream;
use quote::quote;
use typecast_binary_layout::{BinaryLayout, EncodingRevisionError};
use typecast_binary_layout_rs::{BinaryCodec, BinaryTypeMapper};
use typecast_binary_rs::Binary;
use typecast_json_rs::JsonCodec;
use typecast_termbase_layout::{LayoutError, TermbaseLayout};
use typecast_termbase_rs::TermbaseCodec;
use typedef_rs::{
    ImportModuleTable, RuntimeImportTable, RustCodec, RustDeclarationBuilder, RustTypeMapper,
    RustValidation,
};
use typedef_schema::{AdditionTable, RequirementTable, Schema};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModuleError {
    #[error(transparent)]
    EncodingRevision(#[from] EncodingRevisionError),
    #[error(transparent)]
    Termbase(#[from] LayoutError),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CodecSet {
    pub binary: bool,
    pub json: bool,
    pub termbase: bool,
}

pub struct RustSchemaModule<'a> {
    schema: &'a Schema,
    additions: &'a AdditionTable,
    encoding_revision: Option<u32>,
    codecs: CodecSet,
    imports: Option<&'a ImportModuleTable>,
}

impl<'a> RustSchemaModule<'a> {
    #[must_use]
    pub fn new(schema: &'a Schema, additions: &'a AdditionTable, codecs: CodecSet) -> Self {
        Self {
            schema,
            additions,
            encoding_revision: None,
            codecs,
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

    /// Fails when the binary codec lacks the encoding revision or the termbase codec cannot encode the schema.
    pub fn generate(&self) -> Result<TokenStream, ModuleError> {
        let runtime = RuntimeImportTable::new();
        let requirements = RequirementTable::new(self.schema);
        let rust = self.map_imports(RustTypeMapper::new(self.schema, None, &runtime));
        let validation = RustValidation::new(self.schema, &requirements, &runtime);
        let binary_layout = self
            .codecs
            .binary
            .then(|| {
                BinaryLayout::at_revision(
                    self.schema,
                    self.additions,
                    self.encoding_revision.unwrap_or(BinaryLayout::REVISION),
                )
            })
            .transpose()?;
        let binary_types = binary_layout.as_ref().map(|layout| {
            let types = BinaryTypeMapper::new(&Binary, layout, None, &runtime);

            match self.imports {
                Some(imports) => types.with_imports(imports),
                None => types,
            }
        });
        let binary = binary_types.as_ref().map(BinaryCodec::new);
        let termbase_layout = self
            .codecs
            .termbase
            .then(|| TermbaseLayout::new(self.schema, self.additions))
            .transpose()?;
        let termbase = termbase_layout
            .as_ref()
            .map(|layout| TermbaseCodec::new(layout, &rust));
        let json = self
            .codecs
            .json
            .then(|| JsonCodec::new(&rust, &validation, self.additions));
        let mut builder =
            RustDeclarationBuilder::new(&rust, &validation).with_additions(self.additions);

        for codec in [
            binary.as_ref().map(|codec| codec as &dyn RustCodec),
            termbase.as_ref().map(|codec| codec as &dyn RustCodec),
            json.as_ref().map(|codec| codec as &dyn RustCodec),
        ]
        .into_iter()
        .flatten()
        {
            builder = builder.with_codec(codec);
        }

        runtime.declare_names(builder.list_declared_names());

        let patterns = validation.generate_pattern_tables();
        let declarations = builder.generate_declarations();
        let uses = runtime.generate_uses();

        Ok(quote! {
            #uses
            #declarations
            #patterns
        })
    }

    fn map_imports<'r>(&self, rust: RustTypeMapper<'r>) -> RustTypeMapper<'r>
    where
        'a: 'r,
    {
        match self.imports {
            Some(imports) => rust.with_imports(imports),
            None => rust,
        }
    }
}
