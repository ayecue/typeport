use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{PayloadPlan, VariantPlan};
use typecast_rs::runtime::{TYPECAST_DECODE, TYPECAST_ENCODE};
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_rs::{RustIdent, ToLiteral};
use typedef_schema::Payload;

use super::{BinaryCodec, FieldAccess, FieldsCodec};
use crate::CodecRefTable;
use crate::type_mapper::Form;

impl<'a> BinaryCodec<'a> {
    pub(super) fn generate_union(
        &self,
        name: &str,
        variants: &'a [VariantPlan<'a>],
    ) -> TokenStream2 {
        let [
            typecast_encode,
            std_result,
            std_ok,
            typecast_decode,
            std_err,
        ] = self.types.rust().runtime().items([
            TYPECAST_ENCODE,
            STD_RESULT,
            STD_OK,
            TYPECAST_DECODE,
            STD_ERR,
        ]);
        let CodecRefTable {
            codec,
            reader: reader_type,
            writer: writer_type,
            error,
            decode_failure,
            ..
        } = self.types.codec_items();
        let ident = name.to_pascal_ident();
        let writes = variants.iter().map(|plan| {
            let index = plan.index.to_literal();
            let variant = plan.variant.name.to_pascal_ident();
            let guard = self.generate_version_guard(plan.since);

            match &plan.payload {
                PayloadPlan::Unit => quote! {
                    Self::#variant => {
                        #guard
                        writer.write_u32(#index);
                    }
                },
                PayloadPlan::Value(_) => {
                    let write = self.generate_payload_write(plan);

                    quote! {
                        Self::#variant(value) => {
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
                        Self::#variant { #bindings } => {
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
                PayloadPlan::Unit => quote! { #index => Self::#variant, },
                PayloadPlan::Value(shape) => {
                    let read = self.types.generate_validated_read(shape, None, Form::Value);
                    let read = match &plan.variant.payload {
                        Payload::Value(ty) => self.types.import_minors().generate_read(ty, read),
                        Payload::Unit | Payload::Fields(_) => read,
                    };

                    quote! { #index => Self::#variant(#read), }
                }
                PayloadPlan::Fields(fields) => {
                    let fields_codec = FieldsCodec::new(self.types, fields, Form::Value);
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
        let validated_decode = self.generate_validated_decode(&quote!(#ident), None);

        quote! {
            impl #typecast_encode<#codec> for #ident {
                fn encode(&self, writer: &mut #writer_type) -> #std_result<(), #error> {
                    match self {
                        #(#writes)*
                    }
                    #std_ok(())
                }
            }

            impl #typecast_decode<#codec> for #ident {
                fn decode(reader: &mut #reader_type<'_>) -> #std_result<Self, #error> {
                    #std_ok(match reader.read_u32()? {
                        #(#reads)*
                        index => {
                            return #std_err(#error::Decode(#decode_failure::UnknownVariant { index, name: #name }));
                        }
                    })
                }
            }

            #validated_decode
        }
    }

    fn generate_payload_write(&self, plan: &VariantPlan<'_>) -> TokenStream2 {
        let typecast_encode = self.types.rust().runtime().item(TYPECAST_ENCODE);
        let codec = self.types.codec_items().codec;
        let write = quote! { #typecast_encode::<#codec>::encode(value, writer)?; };

        match &plan.variant.payload {
            Payload::Value(ty) => self.types.import_minors().generate_write(ty, write),
            Payload::Unit | Payload::Fields(_) => write,
        }
    }
}
