use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::Ident;
use typecast_binary_layout::{FieldsPlan, PayloadPlan, TagWidth, UnionPlan};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_OPTION, STD_RESULT, TYPEDEF_VALIDATION};
use typedef_rs::{RustDeclarationBuilder, RustDocumentation, RustIdent, ToLiteral};
use typedef_schema::{Field, Payload, TypeDeclaration};

use super::StandaloneBinaryCodec;
use crate::CodecRefTable;
use crate::binary::FieldsCodec;
use crate::binary::ref_ident::RefIdent;
use crate::binary::tags::TagCodec;
use crate::type_mapper::Form;

impl<'a> StandaloneBinaryCodec<'a> {
    fn map_direct_ref_field(&self, field: &Field) -> TokenStream2 {
        let std_option = self.types.rust().runtime().item(STD_OPTION);
        let shape = self.types.rust().schema().resolve_shape(&field.ty);
        let ty = self.types.map_reference(&shape);

        if field.optional {
            quote!(#std_option<#ty>)
        } else {
            ty
        }
    }

    pub(super) fn generate_reference(
        &self,
        name: &str,
        fields: &'a FieldsPlan<'a>,
    ) -> (TokenStream2, TokenStream2) {
        let std_ok = self.types.rust().runtime().item(STD_OK);
        let ident = name.to_ref_ident();
        let owned_ty = self.types.rust().map_declared_type(name);
        let derives = RustDeclarationBuilder::generate_derive_attribute(
            self.types
                .rust()
                .resolve_field_derives(fields.direct_fields.iter().copied())
                .without_copy(),
            &[],
        );
        let members = fields.direct_fields.iter().map(|field| {
            let docs = field.docs.to_doc_attributes();
            let ident = field.name.to_snake_ident();
            let ty = self.map_direct_ref_field(field);

            quote! { #docs pub #ident: #ty }
        });
        let fields_codec = FieldsCodec::new(self.types, fields, Form::Ref);
        let read = fields_codec.generate_read();
        let initializers = fields_codec.generate_initializers();
        let owned_initializers = fields_codec.generate_owned_initializers(Form::Value, |field| {
            let ident = field.name.to_snake_ident();

            quote!(self.#ident)
        });
        let borrow_methods = self.generate_reference_decode(
            &ident,
            &quote! {
                #read
                #std_ok(#ident { #initializers })
            },
        );
        let declaration = quote! {
            #derives
            pub struct #ident<'a> {
                #(#members,)*
            }

            impl<'a> #ident<'a> {
                #[must_use]
                pub fn into_owned(self) -> #owned_ty {
                    #owned_ty { #owned_initializers }
                }
            }
        };

        (declaration, borrow_methods)
    }

    pub(super) fn generate_reference_union(
        &self,
        declaration: &'a TypeDeclaration,
        union_plan: &'a UnionPlan<'a>,
    ) -> (TokenStream2, TokenStream2) {
        let [std_ok, std_err] = self.types.rust().runtime().items([STD_OK, STD_ERR]);
        let CodecRefTable {
            error,
            decode_failure,
            ..
        } = self.types.codec_items();
        let name = declaration.name.as_str();
        let ident = name.to_ref_ident();
        let owned_ty = self.types.rust().map_declared_type(name);
        let variants = &union_plan.variants;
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
                    let fields = fields.direct_fields.iter().map(|field| {
                        let docs = field.docs.to_doc_attributes();
                        let ident = field.name.to_snake_ident();
                        let ty = self.map_direct_ref_field(field);

                        quote! { #docs #ident: #ty }
                    });

                    quote! { #docs #ident { #(#fields),* } }
                }
            }
        });
        let decode_body = if union_plan.tag.constant_width() == Some(TagWidth::Zero)
            && variants.len() == 1
        {
            let plan = &variants[0];
            let variant = plan.variant.name.to_pascal_ident();

            match &plan.payload {
                PayloadPlan::Unit => quote!(#std_ok(#ident::#variant)),
                PayloadPlan::Value(shape) => {
                    let read = self.types.generate_validated_read(shape, None, Form::Ref);
                    let read = match &plan.variant.payload {
                        Payload::Value(ty) => self.types.import_minors().generate_read(ty, read),
                        Payload::Unit | Payload::Fields(_) => read,
                    };

                    quote!(#std_ok(#ident::#variant(#read)))
                }
                PayloadPlan::Fields(fields) => {
                    let fields_codec = FieldsCodec::new(self.types, fields, Form::Ref);
                    let read = fields_codec.generate_read();
                    let initializers = fields_codec.generate_initializers();

                    quote! {
                        #read
                        #std_ok(#ident::#variant { #initializers })
                    }
                }
            }
        } else {
            let tag_read = TagCodec::generate_read(&union_plan.tag);
            let reads = variants.iter().map(|plan| {
                let index = plan.index.to_literal();
                let variant = plan.variant.name.to_pascal_ident();

                match &plan.payload {
                    PayloadPlan::Unit => quote! { #index => #ident::#variant, },
                    PayloadPlan::Value(shape) => {
                        let read = self.types.generate_validated_read(shape, None, Form::Ref);
                        let read = match &plan.variant.payload {
                            Payload::Value(ty) => {
                                self.types.import_minors().generate_read(ty, read)
                            }
                            Payload::Unit | Payload::Fields(_) => read,
                        };

                        quote! { #index => #ident::#variant(#read), }
                    }
                    PayloadPlan::Fields(fields) => {
                        let fields_codec = FieldsCodec::new(self.types, fields, Form::Ref);
                        let read = fields_codec.generate_read();
                        let initializers = fields_codec.generate_initializers();

                        quote! {
                            #index => {
                                #read
                                #ident::#variant { #initializers }
                            }
                        }
                    }
                }
            });

            quote! {
                #std_ok(match #tag_read {
                    #(#reads)*
                    index => {
                        return #std_err(#error::Decode(#decode_failure::UnknownVariant { index, name: #name }));
                    }
                })
            }
        };
        let into_owned_branches = variants.iter().map(|plan| {
            let variant = plan.variant.name.to_pascal_ident();

            match &plan.payload {
                PayloadPlan::Unit => quote! { Self::#variant => #owned_ty::#variant, },
                PayloadPlan::Value(ty) => {
                    let value = self.types.to_owned_value(&quote!(value), ty, Form::Value);

                    quote! { Self::#variant(value) => #owned_ty::#variant(#value), }
                }
                PayloadPlan::Fields(fields) => {
                    let fields_codec = FieldsCodec::new(self.types, fields, Form::Ref);
                    let bindings = Self::generate_bindings(fields);
                    let owned_initializers =
                        fields_codec.generate_owned_initializers(Form::Value, |field| {
                            let binding = field.name.to_binding_ident();

                            quote!(#binding)
                        });

                    quote! { Self::#variant { #bindings } => #owned_ty::#variant { #owned_initializers }, }
                }
            }
        });
        let borrow_methods = self.generate_reference_decode(&ident, &decode_body);
        let declaration = quote! {
            #derives
            pub enum #ident<'a> {
                #(#members,)*
            }

            impl<'a> #ident<'a> {
                #[must_use]
                pub fn into_owned(self) -> #owned_ty {
                    match self {
                        #(#into_owned_branches)*
                    }
                }
            }
        };

        (declaration, borrow_methods)
    }

    fn generate_reference_decode(&self, ident: &Ident, read: &TokenStream2) -> TokenStream2 {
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
            pub fn decode_ref<'a>(reader: &mut #reader_type<'a>) -> #std_result<#ident<'a>, #error> {
                #read
            }

            pub fn decode_ref_with_validation<'a>(
                reader: &mut #reader_type<'a>,
                _: &#typedef_validation,
            ) -> #std_result<#ident<'a>, #error> {
                Self::decode_ref(reader)
            }
        }
    }
}
