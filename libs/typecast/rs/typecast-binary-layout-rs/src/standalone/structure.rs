use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::FieldsPlan;
use typedef_rs::RustIdent;
use typedef_rs::runtime::{STD_OK, STD_RESULT};

use super::StandaloneBinaryCodec;
use crate::binary::{FieldAccess, FieldsCodec};
use crate::{BinaryTypeMapper, CodecRefTable, Form};

impl<'a> StandaloneBinaryCodec<'a> {
    pub(super) fn generate_structure(
        &self,
        name: &str,
        fields: &'a FieldsPlan<'a>,
        borrow_methods: &TokenStream2,
    ) -> TokenStream2 {
        let [std_result, std_ok] = self.types.rust().runtime().items([STD_RESULT, STD_OK]);
        let CodecRefTable {
            reader: reader_type,
            error,
            ..
        } = self.types.codec_items();
        let ty = self.types.rust().map_declared_type(name);
        let codec_ident = BinaryTypeMapper::format_codec_ident(name);
        let fields_codec = FieldsCodec::new(self.types, fields, Form::Value);
        let write = fields_codec.generate_write(|field| {
            let ident = field.name.to_snake_ident();

            FieldAccess::Place(quote!(value.#ident))
        });
        let read = fields_codec.generate_read();
        let initializers = fields_codec.generate_initializers();
        let validated_decode = self.generate_validated_decode(&ty);
        let has_fields = fields.fields().next().is_some();
        let (value_param, writer, reader) = if has_fields {
            (quote!(value), quote!(writer), quote!(reader))
        } else {
            (quote!(_), quote!(_), quote!(_))
        };
        let encode = self.generate_encode_methods(
            &ty,
            &value_param,
            &writer,
            &quote! {
                #write
                #std_ok(())
            },
        );

        quote! {
            pub struct #codec_ident;

            impl #codec_ident {
                #encode

                pub fn decode(#reader: &mut #reader_type<'_>) -> #std_result<#ty, #error> {
                    #read
                    #std_ok(#ty { #initializers })
                }

                #validated_decode

                #borrow_methods
            }
        }
    }
}
