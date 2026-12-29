use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{PayloadPlan, TagWidth, UnionPlan};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{RustIdent, ToLiteral};
use typedef_schema::Payload;

use super::StandaloneBinaryCodec;
use crate::binary::tags::TagCodec;
use crate::binary::{FieldAccess, FieldsCodec};
use crate::{BinaryTypeMapper, CodecRefTable, Form};

impl<'a> StandaloneBinaryCodec<'a> {
    pub(super) fn generate_union(
        &self,
        name: &str,
        union_plan: &'a UnionPlan<'a>,
        borrow_methods: &TokenStream2,
    ) -> TokenStream2 {
        let [std_result, std_ok, std_err] = self
            .types
            .rust()
            .runtime()
            .items([STD_RESULT, STD_OK, STD_ERR]);
        let CodecRefTable {
            reader: reader_type,
            error,
            decode_failure,
            ..
        } = self.types.codec_items();
        let ty = self.types.rust().map_declared_type(name);
        let codec_ident = BinaryTypeMapper::format_codec_ident(name);
        let variants = &union_plan.variants;
        let is_zero_tag = union_plan.tag.constant_width() == Some(TagWidth::Zero);

        let writes = variants.iter().map(|plan| {
            let index = plan.index.to_literal();
            let variant = plan.variant.name.to_pascal_ident();
            let guard = self.generate_version_guard(plan.since);
            let tag_write = TagCodec::generate_write(&union_plan.tag, &quote!(#index));

            match &plan.payload {
                PayloadPlan::Unit => quote! {
                    #ty::#variant => {
                        #guard
                        #tag_write
                    }
                },
                PayloadPlan::Value(shape) => {
                    let write = self.types.generate_encode(shape, &quote!(value));
                    let write = match &plan.variant.payload {
                        Payload::Value(ty) => self.types.import_minors().generate_write(ty, write),
                        Payload::Unit | Payload::Fields(_) => write,
                    };

                    quote! {
                        #ty::#variant(value) => {
                            #guard
                            #tag_write
                            #write
                        }
                    }
                }
                PayloadPlan::Fields(fields) => {
                    let fields_codec = FieldsCodec::new(self.types, fields, Form::Value);
                    let bindings = Self::generate_bindings(fields);
                    let write = fields_codec.generate_write(|field| {
                        let binding = field.name.to_binding_ident();

                        FieldAccess::Reference(quote!(#binding))
                    });

                    quote! {
                        #ty::#variant { #bindings } => {
                            #guard
                            #tag_write
                            #write
                        }
                    }
                }
            }
        });

        let needs_io = !is_zero_tag
            || variants.iter().any(|plan| match &plan.payload {
                PayloadPlan::Unit => false,
                PayloadPlan::Value(_) => true,
                PayloadPlan::Fields(fields) => fields.fields().next().is_some(),
            });
        let writer_ident = if needs_io { quote!(writer) } else { quote!(_) };
        let reader_ident = if needs_io { quote!(reader) } else { quote!(_) };

        let decode_body = if is_zero_tag && variants.len() == 1 {
            let plan = &variants[0];
            let variant = plan.variant.name.to_pascal_ident();

            match &plan.payload {
                PayloadPlan::Unit => quote!(#std_ok(#ty::#variant)),
                PayloadPlan::Value(shape) => {
                    let read = self.types.generate_validated_read(shape, None, Form::Value);
                    let read = match &plan.variant.payload {
                        Payload::Value(ty) => self.types.import_minors().generate_read(ty, read),
                        Payload::Unit | Payload::Fields(_) => read,
                    };

                    quote!(#std_ok(#ty::#variant(#read)))
                }
                PayloadPlan::Fields(fields) => {
                    let fields_codec = FieldsCodec::new(self.types, fields, Form::Value);
                    let read = fields_codec.generate_read();
                    let initializers = fields_codec.generate_initializers();

                    quote! {
                        #read
                        #std_ok(#ty::#variant { #initializers })
                    }
                }
            }
        } else {
            let tag_read = TagCodec::generate_read(&union_plan.tag);
            let reads = variants.iter().map(|plan| {
                let index = plan.index.to_literal();
                let variant = plan.variant.name.to_pascal_ident();

                match &plan.payload {
                    PayloadPlan::Unit => quote! { #index => #ty::#variant, },
                    PayloadPlan::Value(shape) => {
                        let read = self.types.generate_validated_read(shape, None, Form::Value);
                        let read = match &plan.variant.payload {
                            Payload::Value(ty) => {
                                self.types.import_minors().generate_read(ty, read)
                            }
                            Payload::Unit | Payload::Fields(_) => read,
                        };

                        quote! { #index => #ty::#variant(#read), }
                    }
                    PayloadPlan::Fields(fields) => {
                        let fields_codec = FieldsCodec::new(self.types, fields, Form::Value);
                        let read = fields_codec.generate_read();
                        let initializers = fields_codec.generate_initializers();

                        quote! {
                            #index => {
                                #read
                                #ty::#variant { #initializers }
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

        let encode = self.generate_encode_methods(
            &ty,
            &quote!(value),
            &writer_ident,
            &quote! {
                match value {
                    #(#writes)*
                }
                #std_ok(())
            },
        );
        let validated_decode = self.generate_validated_decode(&ty);

        quote! {
            pub struct #codec_ident;

            impl #codec_ident {
                #encode

                pub fn decode(#reader_ident: &mut #reader_type<'_>) -> #std_result<#ty, #error> {
                    #decode_body
                }

                #validated_decode

                #borrow_methods
            }
        }
    }
}
