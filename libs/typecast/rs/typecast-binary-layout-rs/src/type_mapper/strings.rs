use proc_macro2::TokenStream;
use quote::quote;
use typecast_rs::runtime::{TYPECAST_CORE, TYPECAST_ENCODE, TYPECAST_STRING_LAYOUT};
use typedef_rs::RuntimeItem;
use typedef_rs::runtime::{STD_OK, STD_RESULT, STD_SOME};
use typedef_schema::{StringEncoding, TypeShape};

use super::BinaryTypeMapper;
use crate::CodecRefTable;

impl BinaryTypeMapper<'_> {
    /// Returns a layout only for values containing a UTF-16LE string.
    /// Declared types apply their own field layouts.
    pub fn string_layout(&self, shape: &TypeShape<'_>) -> Option<TokenStream> {
        let runtime = self.rust().runtime();

        match shape {
            TypeShape::String(StringEncoding::Utf16Le, _) => {
                let layout = runtime.item(TYPECAST_STRING_LAYOUT);

                Some(quote!(&#layout::Utf16Le))
            }
            TypeShape::List(item, _) | TypeShape::Nullable(item) => self.string_layout(item),
            TypeShape::Record { key, value, .. } => {
                let key = self.string_layout(key);
                let value = self.string_layout(value);

                if key.is_none() && value.is_none() {
                    return None;
                }

                let layout = runtime.item(TYPECAST_STRING_LAYOUT);
                let default = || quote!(&#layout::Utf8);
                let key = key.unwrap_or_else(default);
                let value = value.unwrap_or_else(default);

                Some(quote!(&#layout::Record { key: #key, value: #value }))
            }
            _ => None,
        }
    }

    pub(crate) fn generate_encode(
        &self,
        shape: &TypeShape<'_>,
        value: &TokenStream,
    ) -> TokenStream {
        // The outer layout would also apply to the strings of the declared types within `shape`.
        if self.uses_local_codec(shape) {
            return self.generate_local_encode(shape, value);
        }

        let write = if self.codec().supports_append() {
            quote!(writer.write_value(#value))
        } else {
            let encode = self.rust().runtime().item(TYPECAST_ENCODE);
            let codec = self.codec_items().codec;

            quote!(#encode::<#codec>::encode(#value, writer))
        };

        match self.string_layout(shape) {
            Some(layout) => quote!(writer.with_string_layout(#layout, |writer| #write)?;),
            None => quote!(#write?;),
        }
    }

    fn generate_local_encode(&self, shape: &TypeShape<'_>, value: &TokenStream) -> TokenStream {
        let std_some = self.rust().runtime().item(STD_SOME);
        let supports_append = self.codec().supports_append();

        match shape {
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name)
                if self.is_local_declaration(name) =>
            {
                let codec = Self::format_codec_ident(name);

                if supports_append {
                    let encoder = self.codec_encoder_ident();

                    quote!(writer.write_value(&#encoder(#value, #codec::encode_append))?;)
                } else {
                    quote!(#codec::encode(#value, writer)?;)
                }
            }
            TypeShape::Nullable(inner) => {
                let inner_write = self.generate_encode(inner, &quote!(value));

                if supports_append {
                    let writer = self.codec_items().writer;

                    self.generate_append(
                        shape,
                        value,
                        &quote!(value),
                        &quote!(mut output),
                        &quote! {
                            if let #std_some(value) = value {
                                output.write_byte(1);
                                let writer = &mut #writer::start_append(output);
                                #inner_write
                            } else {
                                output.write_byte(0);
                            }
                        },
                    )
                } else {
                    quote! {
                        if let #std_some(value) = #value {
                            writer.write_byte(1);
                            #inner_write
                        } else {
                            writer.write_byte(0);
                        }
                    }
                }
            }
            TypeShape::List(item, _) => {
                let item_write = self.generate_encode(item, &quote!(item));

                self.generate_entries_encode(
                    shape,
                    value,
                    &quote!(items),
                    &quote!(item),
                    &item_write,
                )
            }
            TypeShape::Record {
                key,
                value: entry_value,
                ..
            } => {
                let key_write = self.generate_encode(key, &quote!(key));
                let value_write = self.generate_encode(entry_value, &quote!(entry_value));

                self.generate_entries_encode(
                    shape,
                    value,
                    &quote!(entries),
                    &quote!((key, entry_value)),
                    &quote!(#key_write #value_write),
                )
            }
            _ => unreachable!("uses_local_codec only matches local declarations and containers"),
        }
    }

    fn generate_entries_encode(
        &self,
        shape: &TypeShape<'_>,
        value: &TokenStream,
        entries: &TokenStream,
        pattern: &TokenStream,
        entry_write: &TokenStream,
    ) -> TokenStream {
        let CodecRefTable {
            writer,
            error,
            encode_failure,
            ..
        } = self.codec_items();

        if !self.codec().supports_append() {
            return quote! {
                writer.write_length(#value.len())?;
                for #pattern in #value {
                    #entry_write
                }
            };
        }

        self.generate_append(
            shape,
            value,
            entries,
            &quote!(output),
            &quote! {
                let writer = &mut #writer::start_append(output);
                let length = u32::try_from(#entries.len())
                    .map_err(|_| #error::Encode(#encode_failure::LengthOverflow))?;
                writer.write_u32(length);
                for #pattern in #entries {
                    #entry_write
                }
            },
        )
    }

    /// The encoder's constructor has no bounds that infer a closure's signature, so the closure declares it.
    fn generate_append(
        &self,
        shape: &TypeShape<'_>,
        value: &TokenStream,
        parameter: &TokenStream,
        output: &TokenStream,
        body: &TokenStream,
    ) -> TokenStream {
        let runtime = self.rust().runtime();
        let [std_ok, std_result] = runtime.items([STD_OK, STD_RESULT]);
        let append = runtime.item(RuntimeItem::import(TYPECAST_CORE, "", "Append"));
        let error = self.codec_items().error;
        let encoder = self.codec_encoder_ident();
        let ty = self.rust().map_type(shape);

        quote! {
            writer.write_value(&#encoder(
                #value,
                |#parameter: &#ty, #output: #append<'_>| -> #std_result<(), #error> {
                    #body
                    #std_ok(())
                },
            ))?;
        }
    }
}
