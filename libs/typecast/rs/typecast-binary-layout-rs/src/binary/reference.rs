use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::Ident;
use typecast_binary_layout::{FieldsPlan, PayloadPlan, VariantPlan};
use typecast_rs::runtime::{TYPECAST_BORROW_DECODE, TYPECAST_DECODE, TYPECAST_VALIDATED_DECODE};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT, TYPEDEF_VALIDATION};
use typedef_rs::{RustDeclarationBuilder, RustDocumentation, RustIdent, ToLiteral};
use typedef_schema::TypeDeclaration;

use super::{BinaryCodec, FieldsCodec};
use crate::CodecRefTable;
use crate::binary::ref_ident::RefIdent;
use crate::type_mapper::Form;

impl<'a> BinaryCodec<'a> {
    /// For types that borrow no input.
    pub fn generate_borrow_decode(&self, ty: &TokenStream2) -> TokenStream2 {
        let [
            typecast_borrow_decode,
            std_result,
            typecast_decode,
            typedef_validation,
            typecast_validated_decode,
        ] = self.types.rust().runtime().items([
            TYPECAST_BORROW_DECODE,
            STD_RESULT,
            TYPECAST_DECODE,
            TYPEDEF_VALIDATION,
            TYPECAST_VALIDATED_DECODE,
        ]);
        let CodecRefTable {
            codec,
            reader: reader_type,
            error,
            ..
        } = self.types.codec_items();

        quote! {
            impl<'de> #typecast_borrow_decode<'de, #codec> for #ty {
                fn decode_ref(reader: &mut #reader_type<'de>) -> #std_result<Self, #error> {
                    #typecast_decode::<#codec>::decode(reader)
                }

                fn decode_ref_with_validation(
                    reader: &mut #reader_type<'de>,
                    validation: &#typedef_validation,
                ) -> #std_result<Self, #error> {
                    #typecast_validated_decode::<#codec>::decode_with_validation(reader, validation)
                }
            }
        }
    }

    pub fn generate_reference(
        &self,
        name: &str,
        fields: &'a FieldsPlan<'a>,
        owned_ty: &TokenStream2,
        form: Form,
    ) -> TokenStream2 {
        self.generate_named_reference(name, &name.to_ref_ident(), fields, owned_ty, form)
    }

    /// Uses a name reserved by the containing module.
    pub fn generate_named_reference(
        &self,
        name: &str,
        ident: &Ident,
        fields: &'a FieldsPlan<'a>,
        owned_ty: &TokenStream2,
        form: Form,
    ) -> TokenStream2 {
        let std_ok = self.types.rust().runtime().item(STD_OK);
        let owned_ident = name.to_pascal_ident();
        let derives = RustDeclarationBuilder::generate_derive_attribute(
            self.types
                .rust()
                .resolve_field_derives(fields.fields().map(|field| field.field))
                .without_copy(),
            &[],
        );
        let members = fields.fields().map(|field| {
            let docs = field.field.docs.to_doc_attributes();
            let ident = field.field.name.to_snake_ident();
            let ty = self.types.map_field(field, Form::Ref);

            quote! { #docs pub #ident: #ty }
        });
        let fields_codec = FieldsCodec::new(self.types, fields, Form::Ref);
        let read = fields_codec.generate_read();
        let initializers = fields_codec.generate_initializers();
        let owned_initializers = fields_codec.generate_owned_initializers(form, |field| {
            let ident = field.name.to_snake_ident();

            quote!(self.#ident)
        });
        let decode = self.generate_reference_decode(
            ident,
            &quote! {
                #read
                #std_ok(Self { #initializers })
            },
        );

        if !self.declares_reference_types {
            return decode;
        }

        quote! {
            #derives
            pub struct #ident<'a> {
                #(#members,)*
            }

            #decode

            impl<'a> #ident<'a> {
                #[must_use]
                pub fn into_owned(self) -> #owned_ty {
                    #owned_ident { #owned_initializers }
                }
            }
        }
    }

    pub(super) fn generate_reference_union(
        &self,
        declaration: &'a TypeDeclaration,
        variants: &'a [VariantPlan<'a>],
    ) -> TokenStream2 {
        let [std_ok, std_err] = self.types.rust().runtime().items([STD_OK, STD_ERR]);
        let CodecRefTable {
            error,
            decode_failure,
            ..
        } = self.types.codec_items();
        let name = declaration.name.as_str();
        let ident = name.to_ref_ident();
        let owned_name = name.to_pascal_ident();
        let derives = RustDeclarationBuilder::generate_derive_attribute(
            self.types
                .rust()
                .resolve_type_derives(declaration)
                .without_copy(),
            &[],
        );
        let members = variants.iter().map(|plan| {
            let docs = plan.variant.docs.to_doc_attributes();
            let ident = plan.variant.name.to_pascal_ident();

            match &plan.payload {
                PayloadPlan::Unit => quote! { #docs #ident },
                PayloadPlan::Value(ty) => {
                    let ty = self.types.map_reference(ty);

                    quote! { #docs #ident(#ty) }
                }
                PayloadPlan::Fields(fields) => {
                    let fields = fields.fields().map(|field| {
                        let docs = field.field.docs.to_doc_attributes();
                        let ident = field.field.name.to_snake_ident();
                        let ty = self.types.map_field(field, Form::Ref);

                        quote! { #docs #ident: #ty }
                    });

                    quote! { #docs #ident { #(#fields),* } }
                }
            }
        });
        let reads = variants.iter().map(|plan| {
            let index = plan.index.to_literal();
            let variant = plan.variant.name.to_pascal_ident();

            match &plan.payload {
                PayloadPlan::Unit => quote! { #index => Self::#variant, },
                PayloadPlan::Value(shape) => {
                    let read = self.types.generate_validated_read(shape, None, Form::Ref);

                    quote! { #index => Self::#variant(#read), }
                }
                PayloadPlan::Fields(fields) => {
                    let fields_codec = FieldsCodec::new(self.types, fields, Form::Ref);
                    let read = fields_codec.generate_read();
                    let initializers = fields_codec.generate_initializers();

                    quote! {
                        #index => {
                            #read
                            Self::#variant { #initializers }
                        }
                    }
                }
            }
        });
        let into_owned_branches = variants.iter().map(|plan| {
            let variant = plan.variant.name.to_pascal_ident();

            match &plan.payload {
                PayloadPlan::Unit => quote! { Self::#variant => #owned_name::#variant, },
                PayloadPlan::Value(ty) => {
                    let value = self.types.to_owned_value(&quote!(value), ty, Form::Value);

                    quote! { Self::#variant(value) => #owned_name::#variant(#value), }
                }
                PayloadPlan::Fields(fields) => {
                    let fields_codec = FieldsCodec::new(self.types, fields, Form::Ref);
                    let bindings = Self::generate_bindings(fields);
                    let owned_initializers = fields_codec.generate_owned_initializers(Form::Value, |field| {
                        let binding = field.name.to_binding_ident();

                        quote!(#binding)
                    });

                    quote! { Self::#variant { #bindings } => #owned_name::#variant { #owned_initializers }, }
                }
            }
        });
        let decode = self.generate_reference_decode(
            &ident,
            &quote! {
                #std_ok(match reader.read_u32()? {
                    #(#reads)*
                    index => {
                        return #std_err(#error::Decode(#decode_failure::UnknownVariant { index, name: #name }));
                    }
                })
            },
        );
        let owned_ty = self.types.rust().map_declared_type(name);

        if !self.declares_reference_types {
            return decode;
        }

        quote! {
            #derives
            pub enum #ident<'a> {
                #(#members,)*
            }

            #decode

            impl<'a> #ident<'a> {
                #[must_use]
                pub fn into_owned(self) -> #owned_ty {
                    match self {
                        #(#into_owned_branches)*
                    }
                }
            }
        }
    }

    fn generate_reference_decode(&self, ident: &Ident, read: &TokenStream2) -> TokenStream2 {
        let [typecast_borrow_decode, std_result, typedef_validation] = self
            .types
            .rust()
            .runtime()
            .items([TYPECAST_BORROW_DECODE, STD_RESULT, TYPEDEF_VALIDATION]);
        let CodecRefTable {
            codec,
            reader: reader_type,
            error,
            ..
        } = self.types.codec_items();

        quote! {
            impl<'a> #typecast_borrow_decode<'a, #codec> for #ident<'a> {
                fn decode_ref(reader: &mut #reader_type<'a>) -> #std_result<Self, #error> {
                    #read
                }

                fn decode_ref_with_validation(
                    reader: &mut #reader_type<'a>,
                    _: &#typedef_validation,
                ) -> #std_result<Self, #error> {
                    #typecast_borrow_decode::<#codec>::decode_ref(reader)
                }
            }
        }
    }
}
