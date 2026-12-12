use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::{TYPECAST_DECODE, TYPECAST_ENCODE, TYPECAST_VALIDATED_DECODE};
use typedef_rs::runtime::{STD_ERR, STD_NONE, STD_OK, STD_RESULT, STD_SOME};
use typedef_rs::{RustDeclarationBuilder, RustIdent};
use typedef_schema::{Payload, TypeDeclaration, Variant};

use super::JsonCodec;
use super::fields::JsonFieldsCodec;
use crate::runtime::{JSON, JSON_DECODE_FAILURE, JSON_ERROR, JSON_READER, JSON_WRITER};

impl JsonCodec<'_> {
    /// An object with one entry: the variant's text, and its value, its fields' object, or an empty object.
    pub(super) fn generate_union(
        &self,
        declaration: &TypeDeclaration,
        variants: &[Variant],
    ) -> TokenStream2 {
        let [
            typecast_encode,
            json,
            typecast_validated_decode,
            json_writer,
            std_result,
            json_error,
            std_ok,
            typecast_decode,
            json_reader,
            std_none,
            std_some,
            std_err,
            json_decode_failure,
        ] = self.rust.runtime().items([
            TYPECAST_ENCODE,
            JSON,
            TYPECAST_VALIDATED_DECODE,
            JSON_WRITER,
            STD_RESULT,
            JSON_ERROR,
            STD_OK,
            TYPECAST_DECODE,
            JSON_READER,
            STD_NONE,
            STD_SOME,
            STD_ERR,
            JSON_DECODE_FAILURE,
        ]);
        let name = &declaration.name;
        let ident = name.to_pascal_ident();
        let encode_branches = variants.iter().map(|variant| {
            let key = declaration.to_item_text(&variant.name);
            let variant_ident = variant.name.to_pascal_ident();
            let guard = self.generate_version_guard(self.additions.resolve_variant_minor(variant));

            match &variant.payload {
                Payload::Unit => quote! {
                    Self::#variant_ident => {
                        #guard
                        writer.write_key(#key);
                        writer.begin_object();
                        writer.end_object();
                    }
                },
                Payload::Value(ty) => {
                    let encode = self.import_minors.generate_write(
                        ty,
                        quote! { #typecast_encode::<#json>::encode(value, writer)?; },
                    );

                    quote! {
                        Self::#variant_ident(value) => {
                            #guard
                            writer.write_key(#key);
                            #encode
                        }
                    }
                }
                Payload::Fields(fields) => {
                    let fields: Vec<_> = fields.iter().collect();
                    let bindings =
                        RustDeclarationBuilder::generate_bindings(fields.iter().copied());
                    let encode = JsonFieldsCodec::new(self, &fields).generate_encode(|field| {
                        let binding = field.name.to_binding_ident();

                        quote!(#binding)
                    });

                    quote! {
                        Self::#variant_ident { #bindings } => {
                            #guard
                            writer.write_key(#key);
                            writer.begin_object();
                            #encode
                            writer.end_object();
                        }
                    }
                }
            }
        });
        let mut fields_structs = Vec::new();
        let decode_branches: Vec<_> = variants.iter().map(|variant| {
            let key = declaration.to_item_text(&variant.name);
            let variant_ident = variant.name.to_pascal_ident();

            match &variant.payload {
                Payload::Unit => {
                    let read_object = self.generate_read_object(
                        &quote!(false),
                        &format!("{}.{}", declaration.name, variant.name),
                    );

                    quote! {
                        #key => {
                            #read_object
                            Self::#variant_ident
                        }
                    }
                }
                Payload::Value(ty) => {
                    let shape = self.rust.schema().resolve_shape(ty);
                    let (constant, validation) = self.resolve_validation(&shape);

                    quote! {
                        #key => {
                            #constant
                            Self::#variant_ident(#typecast_validated_decode::<#json>::decode_with_validation(reader, #validation)?)
                        }
                    }
                }
                Payload::Fields(fields) => {
                    let fields: Vec<_> = fields.iter().collect();
                    let codec = JsonFieldsCodec::new(self, &fields);
                    let fields_ident = JsonFieldsCodec::to_fields_ident(&format!("{}{}", declaration.name, variant.name));
                    let initializers = codec.generate_initializers();
                    let read_object = self.generate_read_object(
                        &quote!(fields.decode_field(key, reader)?),
                        &format!("{}.{}", declaration.name, variant.name),
                    );

                    let object = codec
                        .requires_object()
                        .then(|| quote! { let object = reader.begin_value()?; });

                    fields_structs.push(codec.generate_fields_struct(&fields_ident));

                    quote! {
                        #key => {
                            #object
                            let mut fields = #fields_ident::default();
                            #read_object
                            Self::#variant_ident { #initializers }
                        }
                    }
                }
            }
        }).collect();
        let validated_decode = self.generate_validated_decode(&ident);

        quote! {
            impl #typecast_encode<#json> for #ident {
                fn encode(&self, writer: &mut #json_writer) -> #std_result<(), #json_error> {
                    writer.begin_object();
                    match self {
                        #(#encode_branches)*
                    }
                    writer.end_object();
                    #std_ok(())
                }
            }

            #(#fields_structs)*

            impl #typecast_decode<#json> for #ident {
                fn decode(reader: &mut #json_reader<'_>) -> #std_result<Self, #json_error> {
                    let object = reader.begin_value()?;
                    let mut value = #std_none;
                    let count = reader.read_object(|reader, variant| {
                        if value.is_some() {
                            return #std_ok(false);
                        }
                        value = #std_some(match variant {
                            #(#decode_branches)*
                            variant => {
                                reader.begin_value()?;
                                return #std_err(reader.fail(#json_decode_failure::UnknownVariant {
                                    variant: variant.to_owned(),
                                    name: #name,
                                }));
                            }
                        });
                        #std_ok(true)
                    })?;
                    match value {
                        #std_some(value) if count == 1 => #std_ok(value),
                        _ => #std_err(reader.fail_at(object, #json_decode_failure::VariantCount)),
                    }
                }
            }

            #validated_decode
        }
    }
}
