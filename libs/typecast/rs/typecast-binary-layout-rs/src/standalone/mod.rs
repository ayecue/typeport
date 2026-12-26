mod enumeration;
mod reference;
mod structure;
mod union;

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{FieldsPlan, TypeContent};
use typecast_rs::runtime::{TYPECAST_CORE, TYPECAST_ENCODE};
use typedef_rs::runtime::{STD_ERR, STD_FN, STD_RESULT, TYPEDEF_VALIDATION};
use typedef_rs::{RuntimeItem, RustDeclarationBuilder, ToLiteral};
use typedef_schema::TypeDeclaration;

use crate::CodecRefTable;
use crate::binary::ref_ident::RefIdent;
use crate::type_mapper::BinaryTypeMapper;

pub struct StandaloneBinaryCodec<'a> {
    types: &'a BinaryTypeMapper<'a>,
}

impl<'a> StandaloneBinaryCodec<'a> {
    /// # Panics
    ///
    /// When `types` is not configured for standalone codec structs.
    pub fn new(types: &'a BinaryTypeMapper<'a>) -> Self {
        assert!(
            types.uses_codec_structs(),
            "standalone codecs require BinaryTypeMapper::with_codec_structs"
        );

        Self { types }
    }

    pub fn runtime_marker(&self, krate: &str) -> Option<&'static str> {
        if krate != TYPECAST_CORE && krate != self.types.codec().runtime_crate() {
            return None;
        }

        if self.types.codec().supports_append() {
            return Some("GENERATED_CODE_1_0");
        }

        self.types
            .layout()
            .uses_utf16_le()
            .then_some(typedef_schema::UTF16_LE_MARKER)
    }

    pub fn list_runtime_crates(&self) -> Vec<&'static str> {
        vec![TYPECAST_CORE, self.types.codec().runtime_crate()]
    }

    pub fn list_declared_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .types
            .rust()
            .schema()
            .types()
            .iter()
            .filter(|declaration| declaration.origin.is_none())
            .flat_map(|declaration| {
                let codec_name =
                    BinaryTypeMapper::format_codec_ident(&declaration.name).to_string();
                let has_reference = self
                    .types
                    .layout()
                    .find_type(&declaration.name)
                    .is_some_and(|plan| {
                        !self.types.is_plain_content(&plan.content)
                            && !matches!(plan.content, TypeContent::Enumeration(_))
                    });
                let reference = has_reference.then(|| declaration.name.to_ref_ident().to_string());

                std::iter::once(codec_name).chain(reference)
            })
            .collect();

        if self.needs_codec_encoder() {
            names.push(self.types.codec_encoder_ident().to_string());
        }

        names
    }

    pub fn generate_module_items(&self) -> TokenStream2 {
        let helper = self
            .needs_codec_encoder()
            .then(|| self.generate_codec_encoder());
        let declarations = self
            .types
            .rust()
            .schema()
            .types()
            .iter()
            .filter(|declaration| declaration.origin.is_none())
            .map(|declaration| self.generate_type_items(declaration));

        quote! {
            #helper
            #(#declarations)*
        }
    }

    pub fn generate_type_items(&self, declaration: &'a TypeDeclaration) -> TokenStream2 {
        let plan = self
            .types
            .layout()
            .find_type(&declaration.name)
            .expect("the plan has every declared type");
        let name = plan.name();
        let ty = self.types.rust().map_declared_type(name);

        let (reference, borrow_methods) = if self.types.is_plain_content(&plan.content) {
            (TokenStream2::new(), self.generate_plain_borrow_decode(&ty))
        } else {
            match &plan.content {
                TypeContent::Struct(fields) => self.generate_reference(name, fields),
                TypeContent::Union(variants) => {
                    self.generate_reference_union(plan.declaration, variants)
                }
                TypeContent::Enumeration(_) => {
                    (TokenStream2::new(), self.generate_plain_borrow_decode(&ty))
                }
            }
        };

        let codec = match &plan.content {
            TypeContent::Struct(fields) => self.generate_structure(name, fields, &borrow_methods),
            TypeContent::Union(variants) => self.generate_union(name, variants, &borrow_methods),
            TypeContent::Enumeration(members) => self.generate_enumeration(name, members),
        };

        quote! {
            #reference
            #codec
        }
    }

    fn needs_codec_encoder(&self) -> bool {
        self.types.codec().supports_append()
            && self
                .types
                .rust()
                .schema()
                .types()
                .iter()
                .any(|declaration| declaration.origin.is_none())
    }

    fn generate_codec_encoder(&self) -> TokenStream2 {
        let [typecast_encode, std_fn, std_result] =
            self.types
                .rust()
                .runtime()
                .items([TYPECAST_ENCODE, STD_FN, STD_RESULT]);
        let append =
            self.types
                .rust()
                .runtime()
                .item(RuntimeItem::import(TYPECAST_CORE, "", "Append"));
        let CodecRefTable {
            codec,
            writer,
            error,
            ..
        } = self.types.codec_items();
        let encoder = self.types.codec_encoder_ident();

        quote! {
            struct #encoder<'a, T: ?Sized, F>(&'a T, F);

            impl<T: ?Sized, F> #typecast_encode<#codec> for #encoder<'_, T, F>
            where
                F: #std_fn(&T, #append<'_>) -> #std_result<(), #error>,
            {
                fn encode(&self, writer: &mut #writer) -> #std_result<(), #error> {
                    writer.append(self)
                }

                fn encode_append(&self, output: #append<'_>) -> #std_result<(), #error> {
                    (self.1)(self.0, output)
                }
            }
        }
    }

    pub(super) fn generate_encode_methods(
        &self,
        ty: &TokenStream2,
        value_param: &TokenStream2,
        writer_param: &TokenStream2,
        body: &TokenStream2,
    ) -> TokenStream2 {
        let result = self.types.rust().runtime().item(STD_RESULT);
        let CodecRefTable { writer, error, .. } = self.types.codec_items();

        if !self.types.codec().supports_append() {
            return quote! {
                pub fn encode(#value_param: &#ty, #writer_param: &mut #writer) -> #result<(), #error> {
                    #body
                }
            };
        }

        let append =
            self.types
                .rust()
                .runtime()
                .item(RuntimeItem::import(TYPECAST_CORE, "", "Append"));
        let encoder = self.types.codec_encoder_ident();

        quote! {
            pub fn encode(value: &#ty, writer: &mut #writer) -> #result<(), #error> {
                writer.append(&#encoder(value, Self::encode_append))
            }

            pub fn encode_append(#value_param: &#ty, output: #append<'_>) -> #result<(), #error> {
                let #writer_param = &mut #writer::start_append(output);
                #body
            }
        }
    }

    pub(super) fn generate_validated_decode(&self, ty: &TokenStream2) -> TokenStream2 {
        let [typedef_validation, std_result] = self
            .types
            .rust()
            .runtime()
            .items([TYPEDEF_VALIDATION, STD_RESULT]);
        let CodecRefTable {
            reader: reader_type,
            error,
            ..
        } = self.types.codec_items();

        quote! {
            pub fn decode_with_validation(
                reader: &mut #reader_type<'_>,
                _: &#typedef_validation,
            ) -> #std_result<#ty, #error> {
                Self::decode(reader)
            }
        }
    }

    pub(super) fn generate_plain_borrow_decode(&self, ty: &TokenStream2) -> TokenStream2 {
        let [std_result, typedef_validation] = self
            .types
            .rust()
            .runtime()
            .items([STD_RESULT, TYPEDEF_VALIDATION]);
        let CodecRefTable {
            reader: reader_type,
            error,
            ..
        } = self.types.codec_items();

        quote! {
            pub fn decode_ref(reader: &mut #reader_type<'_>) -> #std_result<#ty, #error> {
                Self::decode(reader)
            }

            pub fn decode_ref_with_validation(
                reader: &mut #reader_type<'_>,
                validation: &#typedef_validation,
            ) -> #std_result<#ty, #error> {
                Self::decode_with_validation(reader, validation)
            }
        }
    }

    pub(super) fn generate_bindings(fields: &FieldsPlan<'_>) -> TokenStream2 {
        RustDeclarationBuilder::generate_bindings(fields.fields().map(|field| field.field))
    }

    pub(super) fn generate_version_guard(&self, minor: u16) -> Option<TokenStream2> {
        let std_err = self.types.rust().runtime().item(STD_ERR);
        let CodecRefTable {
            error,
            encode_failure,
            ..
        } = self.types.codec_items();

        (minor > 0).then(|| {
            let minor = minor.to_literal();

            quote! {
                if writer.minor() < #minor {
                    return #std_err(#error::Encode(#encode_failure::Unavailable));
                }
            }
        })
    }
}
