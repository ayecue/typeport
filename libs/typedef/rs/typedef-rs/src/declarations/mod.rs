mod enumeration;
pub(crate) mod metadata;
mod overlay;
mod structure;
mod union;
pub(crate) mod validation;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
pub use structure::{FieldTypeMapper, StructItem};
use syn::Ident;
use typedef_schema::{
    AdditionTable, Constant, Field, GENERATED_CODE_MARKER, TypeDeclaration, TypeKind,
};

use crate::codec::RustCodec;
use crate::declarations::metadata::RustMetadata;
use crate::declarations::validation::RustValidation;
use crate::runtime::{
    RuntimeItem, STD_OK, STD_RESULT, TYPEDEF_CORE, TYPEDEF_VALIDATABLE, TYPEDEF_VALIDATION,
    TYPEDEF_VALIDATION_ERROR,
};
use crate::type_mapper::names::{RustDocumentation, RustIdent};
use crate::type_mapper::{DeriveSet, RustTypeMapper};

pub struct RustDeclarationBuilder<'r, 's> {
    types: &'r RustTypeMapper<'s>,
    validation: &'r RustValidation<'s>,
    tags: RustMetadata<'s>,
    additions: &'r AdditionTable,
    codecs: Vec<&'r dyn RustCodec>,
}

impl<'r, 's> RustDeclarationBuilder<'r, 's> {
    #[must_use]
    pub fn new(types: &'r RustTypeMapper<'s>, validation: &'r RustValidation<'s>) -> Self {
        static NO_ADDITIONS: AdditionTable = AdditionTable::EMPTY;

        Self {
            types,
            validation,
            tags: RustMetadata::new(types.schema(), types.runtime()),
            additions: &NO_ADDITIONS,
            codecs: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_additions(mut self, additions: &'r AdditionTable) -> Self {
        self.additions = additions;

        self
    }

    #[must_use]
    pub fn with_codec(mut self, codec: &'r dyn RustCodec) -> Self {
        self.codecs.push(codec);

        self
    }

    #[must_use]
    pub fn generate_declarations(&self) -> TokenStream {
        let schema = self.types.schema();
        let constants = schema
            .constants()
            .iter()
            .filter(|constant| constant.origin.is_none())
            .map(|constant| self.generate_constant(constant));
        let declarations = schema
            .types()
            .iter()
            .filter(|declaration| declaration.origin.is_none())
            .map(|declaration| self.generate_declaration(declaration));

        let markers = self.generate_runtime_markers();

        quote! {
            #markers
            #(#constants)*
            #(#declarations)*
        }
    }

    /// Each marker enforces the runtime crate's generated-code contract.
    fn generate_runtime_markers(&self) -> TokenStream {
        let mut crates = vec![TYPEDEF_CORE];

        for runtime in self
            .codecs
            .iter()
            .flat_map(|codec| codec.list_runtime_crates())
        {
            if !crates.contains(&runtime) {
                crates.push(runtime);
            }
        }

        let markers = crates.into_iter().map(|krate| {
            let marker = self
                .codecs
                .iter()
                .find_map(|codec| codec.runtime_marker(krate))
                .unwrap_or(GENERATED_CODE_MARKER);

            self.types
                .runtime()
                .item(RuntimeItem::path(krate, "", marker))
        });

        quote! {
            #(const _: () = #markers;)*
        }
    }

    #[must_use]
    pub fn list_declared_names(&self) -> Vec<String> {
        let schema = self.types.schema();
        let constants = schema
            .constants()
            .iter()
            .filter(|constant| constant.origin.is_none())
            .map(|constant| constant.name.to_ident().to_string());
        let declarations = schema
            .types()
            .iter()
            .filter(|declaration| declaration.origin.is_none())
            .flat_map(|declaration| {
                let codec_names = self
                    .codecs
                    .iter()
                    .flat_map(|codec| codec.list_declared_names(declaration));

                std::iter::once(declaration.name.to_pascal_ident().to_string()).chain(codec_names)
            });

        constants.chain(declarations).collect()
    }

    #[must_use]
    pub fn generate_declaration(&self, declaration: &'s TypeDeclaration) -> TokenStream {
        let item = match &declaration.kind {
            TypeKind::Struct { .. } => self.generate_structure(
                &StructItem {
                    docs: &declaration.docs,
                    tags: &declaration.tags,
                    name: &declaration.name,
                    fields: self.types.schema().resolve_struct_fields(declaration),
                },
                self.types,
            ),
            TypeKind::Union(variants) => self.generate_union(declaration, variants),
            TypeKind::Enumeration(members) => self.generate_enumeration(declaration, members),
        };
        let apply = declaration
            .overlay
            .as_deref()
            .and_then(|original| self.types.schema().find_declaration(original))
            .map(|original| self.generate_overlay_apply(declaration, original));
        let codec_items = self
            .codecs
            .iter()
            .map(|codec| codec.generate_type_items(declaration));

        quote! {
            #item
            #apply
            #(#codec_items)*
        }
    }

    #[must_use]
    pub fn generate_constant(&self, constant: &'s Constant) -> TokenStream {
        let schema = self.types.schema();
        let docs = constant.docs.to_doc_attributes();
        let ident = constant.name.to_ident();
        let shape = schema.resolve_shape(&constant.ty);
        let ty = self.types.map_constant_type(&shape);
        let value = schema
            .resolve_value(&constant.value, &constant.ty)
            .expect("SchemaCheck verifies that constants match their types");
        let value = self.types.map_constant_value(&value, &shape);

        quote! {
            #docs
            pub const #ident: #ty = #value;
        }
    }

    #[must_use]
    pub fn generate_bindings<'f>(fields: impl IntoIterator<Item = &'f Field>) -> TokenStream {
        let fields = fields.into_iter().map(|field| {
            let binding = field.name.to_binding_ident();

            Self::generate_field_init(&field.name.to_snake_ident(), &quote!(#binding))
        });

        quote! { #(#fields),* }
    }

    /// Omits `value` when it is the variable named by `ident`.
    #[must_use]
    pub fn generate_field_init(ident: &Ident, value: &TokenStream) -> TokenStream {
        if *ident == value.to_string() {
            quote!(#ident)
        } else {
            quote!(#ident: #value)
        }
    }

    #[must_use]
    pub fn generate_derive_attribute(derives: DeriveSet, traits: &[&str]) -> TokenStream {
        let copy = derives.copy.then(|| quote!(, Copy));
        let eq = derives.eq.then(|| quote!(, Eq, Hash));
        let traits = traits.iter().map(|name| format_ident!("{name}"));

        quote! {
            #[derive(Debug, Clone #copy, PartialEq #eq #(, #traits)*)]
        }
    }

    fn generate_validatable_impl(
        &self,
        ty: &TokenStream,
        generics: Option<&TokenStream>,
        validation: &TokenStream,
    ) -> TokenStream {
        let [
            typedef_validatable,
            typedef_validation,
            std_result,
            typedef_validation_error,
            std_ok,
        ] = self.types.runtime().items([
            TYPEDEF_VALIDATABLE,
            TYPEDEF_VALIDATION,
            STD_RESULT,
            TYPEDEF_VALIDATION_ERROR,
            STD_OK,
        ]);

        quote! {
            impl #generics #typedef_validatable for #ty {
                fn validate(&self, _: &#typedef_validation) -> #std_result<(), #typedef_validation_error> {
                    #validation
                    #std_ok(())
                }
            }
        }
    }
}
