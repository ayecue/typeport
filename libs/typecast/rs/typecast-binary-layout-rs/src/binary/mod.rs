mod enumeration;
mod fields;
pub(crate) mod ref_ident;
mod reference;
pub(crate) mod tags;
mod union;

pub use fields::{FieldAccess, FieldsCodec};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{FieldsPlan, TypeContent};
use typecast_rs::runtime::{
    TYPECAST_CORE, TYPECAST_DECODE, TYPECAST_ENCODE, TYPECAST_VALIDATED_DECODE,
};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT, TYPEDEF_VALIDATION};
use typedef_rs::{RuntimeItem, RustCodec, RustDeclarationBuilder, RustIdent, ToLiteral};
use typedef_schema::TypeDeclaration;

use crate::CodecRefTable;
use crate::binary::ref_ident::RefIdent;
use crate::type_mapper::{BinaryTypeMapper, Form};

pub struct BinaryCodec<'a> {
    types: &'a BinaryTypeMapper<'a>,
    declares_reference_types: bool,
}

impl<'a> BinaryCodec<'a> {
    pub fn new(types: &'a BinaryTypeMapper<'a>) -> Self {
        Self {
            types,
            declares_reference_types: true,
        }
    }

    #[must_use]
    pub fn without_reference_types(mut self) -> Self {
        self.declares_reference_types = false;

        self
    }

    pub fn generate_structure(
        &self,
        ty: &TokenStream2,
        generics: Option<&TokenStream2>,
        fields: &'a FieldsPlan<'a>,
        form: Form,
    ) -> TokenStream2 {
        let [typecast_encode, std_result, std_ok, typecast_decode] = self
            .types
            .rust()
            .runtime()
            .items([TYPECAST_ENCODE, STD_RESULT, STD_OK, TYPECAST_DECODE]);
        let CodecRefTable {
            codec,
            reader: reader_type,
            error,
            ..
        } = self.types.codec_items();
        let fields_codec = FieldsCodec::new(self.types, fields, form);
        let write = fields_codec.generate_write(|field| {
            let ident = field.name.to_snake_ident();

            FieldAccess::Place(quote!(self.#ident))
        });
        let read = fields_codec.generate_read();
        let initializers = fields_codec.generate_initializers();
        let validated_decode = self.generate_validated_decode(ty, generics);
        let (writer, reader) = if fields.fields().next().is_some() {
            (quote!(writer), quote!(reader))
        } else {
            (quote!(_), quote!(_))
        };

        let encoder = self.generate_encoder(
            &writer,
            &quote! {
                #write
                #std_ok(())
            },
        );

        quote! {
            impl #generics #typecast_encode<#codec> for #ty {
                #encoder
            }

            impl #generics #typecast_decode<#codec> for #ty {
                fn decode(#reader: &mut #reader_type<'_>) -> #std_result<Self, #error> {
                    #read
                    #std_ok(Self { #initializers })
                }
            }

            #validated_decode
        }
    }

    fn generate_encoder(&self, name: &TokenStream2, body: &TokenStream2) -> TokenStream2 {
        let result = self.types.rust().runtime().item(STD_RESULT);
        let CodecRefTable { writer, error, .. } = self.types.codec_items();

        if !self.types.codec().supports_append() {
            return quote! {
                fn encode(&self, #name: &mut #writer) -> #result<(), #error> {
                    #body
                }
            };
        }

        let output =
            self.types
                .rust()
                .runtime()
                .item(RuntimeItem::import(TYPECAST_CORE, "", "Append"));

        quote! {
            fn encode(&self, writer: &mut #writer) -> #result<(), #error> {
                writer.append(self)
            }

            fn encode_append(&self, output: #output<'_>) -> #result<(), #error> {
                let #name = &mut #writer::start_append(output);
                #body
            }
        }
    }

    fn generate_bindings(fields: &FieldsPlan<'_>) -> TokenStream2 {
        RustDeclarationBuilder::generate_bindings(fields.direct_fields.iter().copied())
    }

    fn generate_validated_decode(
        &self,
        ty: &TokenStream2,
        generics: Option<&TokenStream2>,
    ) -> TokenStream2 {
        let [
            typecast_validated_decode,
            typedef_validation,
            std_result,
            typecast_decode,
        ] = self.types.rust().runtime().items([
            TYPECAST_VALIDATED_DECODE,
            TYPEDEF_VALIDATION,
            STD_RESULT,
            TYPECAST_DECODE,
        ]);
        let CodecRefTable {
            codec,
            reader: reader_type,
            error,
            ..
        } = self.types.codec_items();

        quote! {
            impl #generics #typecast_validated_decode<#codec> for #ty {
                fn decode_with_validation(
                    reader: &mut #reader_type<'_>,
                    _: &#typedef_validation,
                ) -> #std_result<Self, #error> {
                    #typecast_decode::<#codec>::decode(reader)
                }
            }
        }
    }

    fn generate_version_guard(&self, minor: u16) -> Option<TokenStream2> {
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

impl RustCodec for BinaryCodec<'_> {
    fn runtime_marker(&self, krate: &str) -> Option<&'static str> {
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

    fn list_runtime_crates(&self) -> Vec<&'static str> {
        vec![TYPECAST_CORE, self.types.codec().runtime_crate()]
    }

    fn list_declared_names(&self, declaration: &TypeDeclaration) -> Vec<String> {
        let has_reference = self.declares_reference_types
            && self
                .types
                .layout()
                .find_type(&declaration.name)
                .is_some_and(|plan| {
                    !self.types.is_plain_content(&plan.content)
                        && !matches!(plan.content, TypeContent::Enumeration(_))
                });

        if has_reference {
            vec![declaration.name.to_ref_ident().to_string()]
        } else {
            Vec::new()
        }
    }

    fn generate_type_items(&self, declaration: &TypeDeclaration) -> TokenStream2 {
        let plan = self
            .types
            .layout()
            .find_type(&declaration.name)
            .expect("the plan has every declared type");
        let name = plan.name();
        let ident = name.to_pascal_ident();
        let codec = match &plan.content {
            TypeContent::Struct(fields) => {
                self.generate_structure(&quote!(#ident), None, fields, Form::Value)
            }
            TypeContent::Union(variants) => self.generate_union(name, variants),
            TypeContent::Enumeration(members) => self.generate_enumeration(name, members),
        };
        let reference = if self.types.is_plain_content(&plan.content) {
            self.generate_borrow_decode(&quote!(#ident))
        } else {
            match &plan.content {
                TypeContent::Struct(fields) => {
                    self.generate_reference(name, fields, &quote!(#ident), Form::Value)
                }
                TypeContent::Union(variants) => {
                    self.generate_reference_union(plan.declaration, variants)
                }
                TypeContent::Enumeration(_) => self.generate_borrow_decode(&quote!(#ident)),
            }
        };

        quote! {
            #codec
            #reference
        }
    }
}
