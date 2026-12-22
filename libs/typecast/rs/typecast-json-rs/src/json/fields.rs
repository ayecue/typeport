use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::Ident;
use typecast_rs::runtime::TYPECAST_ENCODE;
use typedef_rs::runtime::{STD_ERR, STD_NONE, STD_OK, STD_OPTION, STD_RESULT, STD_SOME};
use typedef_rs::{RustIdent, ToLiteral};
use typedef_schema::{Field, FillSource, Name, TypeShape, Value};

use super::JsonCodec;
use crate::runtime::{JSON, JSON_DECODE_FAILURE, JSON_ERROR, JSON_READER, JSON_STRUCT};

pub(super) struct JsonFieldsCodec<'c, 'a> {
    codec: &'c JsonCodec<'a>,
    fields: &'c [&'c Field],
}

impl<'c, 'a> JsonFieldsCodec<'c, 'a> {
    pub(super) fn new(codec: &'c JsonCodec<'a>, fields: &'c [&'c Field]) -> Self {
        Self { codec, fields }
    }

    pub(super) fn to_fields_ident(name: &str) -> Ident {
        format_ident!("{}JsonFieldTable", Name::from_pascal(name).to_pascal())
    }

    pub(super) fn generate_encode(&self, access: impl Fn(&Field) -> TokenStream2) -> TokenStream2 {
        let [json_struct, typecast_encode, json, std_some] =
            self.codec
                .rust
                .runtime()
                .items([JSON_STRUCT, TYPECAST_ENCODE, JSON, STD_SOME]);
        let entries = self.fields.iter().map(|field| {
            let value = access(field);
            let key = Self::to_key(field);
            let imports = &self.codec.import_minors;
            let entry = if field.flatten {
                imports.generate_write(
                    &field.ty,
                    quote! { #json_struct::encode_fields(#value, writer)?; },
                )
            } else if field.optional {
                let encode = imports.generate_write(
                    &field.ty,
                    quote! { #typecast_encode::<#json>::encode(value, writer)?; },
                );

                quote! {
                    if let #std_some(value) = #value {
                        writer.write_key(#key);
                        #encode
                    }
                }
            } else {
                let encode = imports.generate_write(
                    &field.ty,
                    quote! { #typecast_encode::<#json>::encode(#value, writer)?; },
                );

                quote! {
                    writer.write_key(#key);
                    #encode
                }
            };

            match self.codec.additions.resolve_field_minor(field) {
                0 => entry,
                since => {
                    let since = since.to_literal();

                    quote! {
                        if writer.minor() >= #since {
                            #entry
                        }
                    }
                }
            }
        });

        quote! { #(#entries)* }
    }

    pub(super) fn generate_fields_struct(&self, ident: &Ident) -> TokenStream2 {
        let [
            json_struct,
            std_option,
            std_ok,
            json_reader,
            std_result,
            json_error,
        ] = self.codec.rust.runtime().items([
            JSON_STRUCT,
            STD_OPTION,
            STD_OK,
            JSON_READER,
            STD_RESULT,
            JSON_ERROR,
        ]);
        let schema = self.codec.rust.schema();
        let field_states = self.fields.iter().map(|field| {
            let name = field.name.to_snake_ident();
            let ty = self.codec.rust.map_type(&schema.resolve_shape(&field.ty));

            if field.flatten {
                quote! { #name: <#ty as #json_struct>::FieldTable }
            } else {
                quote! { #name: #std_option<#ty> }
            }
        });
        let branches: Vec<_> = self
            .fields
            .iter()
            .filter(|field| !field.flatten)
            .map(|field| {
                let name = field.name.to_snake_ident();
                let keys: Vec<_> = std::iter::once(Self::to_key(field))
                    .chain(field.to_json_previous_key())
                    .collect();
                let (constant, validation) = self
                    .codec
                    .resolve_validation(&schema.resolve_shape(&field.ty));
                let read = quote! {
                    #constant
                    reader.read_field(&mut self.#name, #validation)?;
                };

                (keys, read)
            })
            .collect();
        let flatten_reads = self
            .fields
            .iter()
            .filter(|field| field.flatten)
            .map(|field| {
                let name = field.name.to_snake_ident();
                let ty = self.codec.rust.map_type(&schema.resolve_shape(&field.ty));

                quote!(<#ty as #json_struct>::decode_field(&mut self.#name, key, reader)?)
            })
            .collect::<Vec<_>>();
        let is_flatten_field = if flatten_reads.is_empty() {
            quote!(false)
        } else {
            quote!(#(#flatten_reads)||*)
        };
        let decode_field = match branches.as_slice() {
            [] => quote!(#std_ok(#is_flatten_field)),
            [(keys, read)] => quote! {
                if #(key == #keys)||* {
                    #read
                    #std_ok(true)
                } else {
                    #std_ok(#is_flatten_field)
                }
            },
            branches => {
                let branches = branches.iter().map(|(keys, read)| {
                    quote! {
                        #(#keys)|* => {
                            #read
                        }
                    }
                });

                quote! {
                    match key {
                        #(#branches)*
                        _ => return #std_ok(#is_flatten_field),
                    }
                    #std_ok(true)
                }
            }
        };

        quote! {
            #[doc(hidden)]
            #[derive(Default)]
            pub struct #ident {
                #(#field_states,)*
            }

            impl #ident {
                fn decode_field(&mut self, key: &str, reader: &mut #json_reader<'_>) -> #std_result<bool, #json_error> {
                    #decode_field
                }
            }
        }
    }

    pub(super) fn requires_object(&self) -> bool {
        let schema = self.codec.rust.schema();

        self.fields.iter().any(|field| {
            field.flatten || (!field.optional && schema.resolve_default(field).is_none())
        })
    }

    pub(super) fn generate_initializers(&self) -> TokenStream2 {
        let [
            json_struct,
            std_some,
            std_none,
            std_err,
            json_decode_failure,
        ] = self.codec.rust.runtime().items([
            JSON_STRUCT,
            STD_SOME,
            STD_NONE,
            STD_ERR,
            JSON_DECODE_FAILURE,
        ]);
        let schema = self.codec.rust.schema();
        let fills = self
            .fields
            .iter()
            .filter(|field| field.fill.is_some())
            .map(|field| self.generate_fill(field));
        let initializers = self.fields.iter().filter(|field| field.fill.is_none()).map(|field| {
            let name = field.name.to_snake_ident();

            if field.flatten {
                let ty = self.codec.rust.map_type(&schema.resolve_shape(&field.ty));

                return quote! {
                    #name: <#ty as #json_struct>::finish_fields(fields.#name, reader, object)?
                };
            }

            let shape = schema.resolve_shape(&field.ty);
            let default = schema
                .resolve_default(field)
                .filter(|_| !field.optional);
            let key = Self::to_key(field);

            match default {
                Some(default) => {
                    let value = self.generate_fallback(&quote!(fields.#name), &default, &shape);

                    quote! { #name: #value }
                }
                None if field.optional => quote! { #name: fields.#name },
                None => quote! {
                    #name: match fields.#name {
                        #std_some(value) => value,
                        #std_none => {
                            return #std_err(reader.fail_at(object, #json_decode_failure::MissingField(#key)));
                        }
                    }
                },
            }
        });

        quote! { #(#fills,)* #(#initializers),* }
    }

    fn generate_fill(&self, field: &Field) -> TokenStream2 {
        let [std_some, std_none, std_err, json_decode_failure] =
            self.codec
                .rust
                .runtime()
                .items([STD_SOME, STD_NONE, STD_ERR, JSON_DECODE_FAILURE]);
        let schema = self.codec.rust.schema();
        let name = field.name.to_snake_ident();
        let shape = schema.resolve_shape(&field.ty);
        let map_literal = |literal| {
            let value = schema
                .resolve_value(literal, &field.ty)
                .expect("a fill literal has the field's type");

            self.codec.rust.map_value(&value, &shape)
        };
        let value = match field.fill.as_ref().expect("a fill field") {
            FillSource::Constant(literal) => {
                let value = schema
                    .resolve_value(literal, &field.ty)
                    .expect("a fill literal has the field's type");
                let value = self.generate_fallback(&quote!(fields.#name), &value, &shape);

                return quote! { #name: #value };
            }
            FillSource::Copy(source) => {
                let source_field = self
                    .fields
                    .iter()
                    .copied()
                    .find(|candidate| candidate.name == *source)
                    .expect("a fill source is a field of the same struct");
                let source_name = source.to_snake_ident();
                let source_key = Self::to_key(source_field);
                let copy = if self
                    .codec
                    .rust
                    .resolve_derives(&schema.resolve_shape(&source_field.ty))
                    .copy
                {
                    quote!(*source)
                } else {
                    quote!(source.clone())
                };

                quote! {
                    match fields.#source_name.as_ref() {
                        #std_some(source) => #copy,
                        #std_none => {
                            return #std_err(reader.fail_at(object, #json_decode_failure::MissingField(#source_key)));
                        }
                    }
                }
            }
            FillSource::Map {
                field: source,
                values,
            } => {
                let source_field = self
                    .fields
                    .iter()
                    .copied()
                    .find(|candidate| candidate.name == *source)
                    .expect("a fill source is a field of the same struct");
                let source_name = source.to_snake_ident();
                let source_shape = schema.resolve_shape(&source_field.ty);
                let source_key = Self::to_key(source_field);
                let variations = values.iter().map(|(from, to)| {
                    let from = schema
                        .resolve_value(from, &source_field.ty)
                        .expect("a map key has the source field's type");
                    let pattern = self.codec.rust.map_value(&from, &source_shape);
                    let value = map_literal(to);

                    quote!(#pattern => #value,)
                });

                quote! {
                    match fields.#source_name.as_ref() {
                        #std_some(source) => match source { #(#variations)* },
                        #std_none => {
                            return #std_err(reader.fail_at(object, #json_decode_failure::MissingField(#source_key)));
                        }
                    }
                }
            }
        };

        quote! {
            #name: match fields.#name {
                #std_some(value) => value,
                #std_none => #value,
            }
        }
    }

    /// Uses the cheapest of `unwrap_or_default`, `unwrap_or` and `unwrap_or_else`, evaluating `value` only when required.
    fn generate_fallback(
        &self,
        option: &TokenStream2,
        value: &Value,
        shape: &TypeShape<'_>,
    ) -> TokenStream2 {
        match value {
            Value::StructDefaults => quote!(#option.unwrap_or_default()),
            Value::List(items) if items.is_empty() => quote!(#option.unwrap_or_default()),
            Value::Record(entries) if entries.is_empty() => quote!(#option.unwrap_or_default()),
            Value::Null
            | Value::Bool(_)
            | Value::Char(_)
            | Value::Integer(_)
            | Value::Float(_)
            | Value::Member { .. } => {
                let value = self.codec.rust.map_value(value, shape);

                quote!(#option.unwrap_or(#value))
            }
            _ => {
                let value = self.codec.rust.map_value(value, shape);

                quote!(#option.unwrap_or_else(|| #value))
            }
        }
    }

    fn to_key(field: &Field) -> String {
        field.to_json_key()
    }
}
