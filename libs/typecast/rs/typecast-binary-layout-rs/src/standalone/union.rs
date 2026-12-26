use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{PayloadPlan, VariantPlan};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{RustIdent, ToLiteral};
use typedef_schema::Payload;

use super::StandaloneBinaryCodec;
use crate::binary::{FieldAccess, FieldsCodec};
use crate::{BinaryTypeMapper, CodecRefTable, Form};

impl<'a> StandaloneBinaryCodec<'a> {
    pub(super) fn generate_union(
        &self,
        name: &str,
        variants: &'a [VariantPlan<'a>],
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
        let writes = variants.iter().map(|plan| {
            let index = plan.index.to_literal();
            let variant = plan.variant.name.to_pascal_ident();
            let guard = self.generate_version_guard(plan.since);

            match &plan.payload {
                PayloadPlan::Unit => quote! {
                    #ty::#variant => {
                        #guard
                        writer.write_u32(#index);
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
                            writer.write_u32(#index);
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
                            writer.write_u32(#index);
                            #write
                        }
                    }
                }
            }
        });
        let reads = variants.iter().map(|plan| {
            let index = plan.index.to_literal();
            let variant = plan.variant.name.to_pascal_ident();

            match &plan.payload {
                PayloadPlan::Unit => quote! { #index => #ty::#variant, },
                PayloadPlan::Value(shape) => {
                    let read = self.types.generate_validated_read(shape, None, Form::Value);
                    let read = match &plan.variant.payload {
                        Payload::Value(ty) => self.types.import_minors().generate_read(ty, read),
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
        let encode = self.generate_encode_methods(
            &ty,
            &quote!(value),
            &quote!(writer),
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

                pub fn decode(reader: &mut #reader_type<'_>) -> #std_result<#ty, #error> {
                    #std_ok(match reader.read_u32()? {
                        #(#reads)*
                        index => {
                            return #std_err(#error::Decode(#decode_failure::UnknownVariant { index, name: #name }));
                        }
                    })
                }

                #validated_decode

                #borrow_methods
            }
        }
    }
}
