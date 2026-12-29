use proc_macro2::TokenStream;
use quote::quote;
use typecast_binary_layout::{IntEncoding, LengthEncoding, ListEncoding};
use typecast_rs::runtime::{TYPECAST_CORE, TYPECAST_ENCODE, TYPECAST_STRING_LAYOUT};
use typedef_rs::RuntimeItem;
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT, STD_SOME};
use typedef_schema::{NumberKind, StringEncoding, TypeShape};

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

    /// Whether this type shape uses a specialized rev-1 wire encoding that differs from the
    /// generic `Encode`/`Decode` trait implementation.
    pub(crate) fn needs_specialized_codec(shape: &TypeShape<'_>) -> bool {
        match shape {
            TypeShape::Number(kind, bounds) => Self::is_specialized_int(*kind, bounds),
            TypeShape::Bytes(length) => {
                !matches!(LengthEncoding::resolve(*length), LengthEncoding::Varuint)
            }
            TypeShape::String(StringEncoding::Utf8, req) => {
                !matches!(LengthEncoding::resolve(req.length), LengthEncoding::Varuint)
            }
            TypeShape::String(StringEncoding::Utf16Le, req) => !matches!(
                LengthEncoding::resolve_utf16_le(req.length),
                LengthEncoding::Varuint
            ),
            TypeShape::List(item, length) => {
                !matches!(LengthEncoding::resolve(*length), LengthEncoding::Varuint)
                    || matches!(
                        ListEncoding::resolve(item),
                        ListEncoding::PackedBool
                            | ListEncoding::PackedNullableBool
                            | ListEncoding::PresenceBitset
                    )
                    || Self::needs_specialized_codec(item)
            }
            TypeShape::Record { key, value, length } => {
                !matches!(LengthEncoding::resolve(*length), LengthEncoding::Varuint)
                    || Self::needs_specialized_codec(key)
                    || Self::needs_specialized_codec(value)
            }
            TypeShape::Nullable(inner) => Self::needs_specialized_codec(inner),
            _ => false,
        }
    }

    pub(crate) fn is_specialized_int(kind: NumberKind, bounds: &typedef_schema::Range) -> bool {
        let encoding = IntEncoding::resolve(kind, bounds);

        !matches!(
            (kind, encoding),
            (NumberKind::U8, IntEncoding::FixedU8 { min: 0 })
                | (NumberKind::I8, IntEncoding::FixedI8)
                | (
                    NumberKind::U16 | NumberKind::U32 | NumberKind::U64,
                    IntEncoding::UnsignedVarint { min: 0 },
                )
                | (
                    NumberKind::I16 | NumberKind::I32 | NumberKind::I64,
                    IntEncoding::ZigzagVarint
                )
                | (NumberKind::Fixed32, IntEncoding::Fixed32)
                | (NumberKind::Fixed64, IntEncoding::Fixed64)
                | (NumberKind::F32, IntEncoding::F32)
                | (NumberKind::F64, IntEncoding::F64)
        )
    }

    pub(crate) fn generate_encode(
        &self,
        shape: &TypeShape<'_>,
        value: &TokenStream,
    ) -> TokenStream {
        if Self::needs_specialized_codec(shape) {
            return self.generate_specialized_encode(shape, value);
        }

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

    pub(crate) fn generate_length_write(
        &self,
        encoding: LengthEncoding,
        len_expr: &TokenStream,
    ) -> TokenStream {
        let std_err = self.rust().runtime().item(STD_ERR);
        let CodecRefTable {
            error,
            encode_failure,
            ..
        } = self.codec_items();

        match encoding {
            LengthEncoding::Exact(expected) => {
                let expected = expected as usize;

                quote! {
                    if (#len_expr) != #expected {
                        return #std_err(#error::Encode(#encode_failure::OutOfRange));
                    }
                }
            }
            LengthEncoding::FixedU8 { min } => {
                let min = min as usize;

                if min == 0 {
                    quote! {
                        let encoded_len = u8::try_from(#len_expr)
                            .map_err(|_| #error::Encode(#encode_failure::OutOfRange))?;
                        writer.write_byte(encoded_len);
                    }
                } else {
                    quote! {
                        let encoded_len = (#len_expr)
                            .checked_sub(#min)
                            .and_then(|diff| u8::try_from(diff).ok())
                            .ok_or(#error::Encode(#encode_failure::OutOfRange))?;
                        writer.write_byte(encoded_len);
                    }
                }
            }
            LengthEncoding::FixedU16 { min } => {
                let min = min as usize;

                quote! {
                    let encoded_len = (#len_expr)
                        .checked_sub(#min)
                        .and_then(|diff| u16::try_from(diff).ok())
                        .ok_or(#error::Encode(#encode_failure::OutOfRange))?;
                    writer.write_fixed16(encoded_len);
                }
            }
            LengthEncoding::OffsetVaruint { min } => {
                let min = min as usize;

                quote! {
                    let encoded_len = (#len_expr)
                        .checked_sub(#min)
                        .ok_or(#error::Encode(#encode_failure::OutOfRange))?;
                    writer.write_length(encoded_len)?;
                }
            }
            LengthEncoding::Varuint => quote!(writer.write_length(#len_expr)?;),
        }
    }

    pub(crate) fn generate_int_encode(
        &self,
        encoding: IntEncoding,
        value: &TokenStream,
    ) -> TokenStream {
        let std_err = self.rust().runtime().item(STD_ERR);
        let CodecRefTable {
            error,
            encode_failure,
            ..
        } = self.codec_items();

        match encoding {
            IntEncoding::Constant(expected) => quote! {{
                let int_val = #value;
                if i128::from(*int_val) != #expected {
                    return #std_err(#error::Encode(#encode_failure::OutOfRange));
                }
            }},
            IntEncoding::FixedU8 { min } => {
                if min == 0 {
                    quote! {{
                        let int_val = #value;
                        let encoded = u8::try_from(i128::from(*int_val))
                            .map_err(|_| #error::Encode(#encode_failure::OutOfRange))?;
                        writer.write_byte(encoded);
                    }}
                } else {
                    quote! {{
                        let int_val = #value;
                        let encoded = u8::try_from(i128::from(*int_val) - #min)
                            .map_err(|_| #error::Encode(#encode_failure::OutOfRange))?;
                        writer.write_byte(encoded);
                    }}
                }
            }
            IntEncoding::FixedU16 { min } => {
                if min == 0 {
                    quote! {{
                        let int_val = #value;
                        let encoded = u16::try_from(i128::from(*int_val))
                            .map_err(|_| #error::Encode(#encode_failure::OutOfRange))?;
                        writer.write_fixed16(encoded);
                    }}
                } else {
                    quote! {{
                        let int_val = #value;
                        let encoded = u16::try_from(i128::from(*int_val) - #min)
                            .map_err(|_| #error::Encode(#encode_failure::OutOfRange))?;
                        writer.write_fixed16(encoded);
                    }}
                }
            }
            IntEncoding::UnsignedVarint { min } => {
                if min == 0 {
                    quote! {{
                        let int_val = #value;
                        let encoded = u64::try_from(i128::from(*int_val))
                            .map_err(|_| #error::Encode(#encode_failure::OutOfRange))?;
                        writer.write_varuint(encoded);
                    }}
                } else {
                    quote! {{
                        let int_val = #value;
                        let encoded = u64::try_from(i128::from(*int_val) - #min)
                            .map_err(|_| #error::Encode(#encode_failure::OutOfRange))?;
                        writer.write_varuint(encoded);
                    }}
                }
            }
            IntEncoding::NegatedVarint { max } => quote! {{
                let int_val = #value;
                let encoded = u64::try_from(#max - i128::from(*int_val))
                    .map_err(|_| #error::Encode(#encode_failure::OutOfRange))?;
                writer.write_varuint(encoded);
            }},
            IntEncoding::FixedI8
            | IntEncoding::Fixed32
            | IntEncoding::Fixed64
            | IntEncoding::F32
            | IntEncoding::F64
            | IntEncoding::ZigzagVarint => {
                unreachable!("non-specialized int uses standard encode")
            }
        }
    }

    fn generate_specialized_encode(
        &self,
        shape: &TypeShape<'_>,
        value: &TokenStream,
    ) -> TokenStream {
        let std_some = self.rust().runtime().item(STD_SOME);

        match shape {
            TypeShape::Number(kind, bounds) => {
                let encoding = IntEncoding::resolve(*kind, bounds);

                self.generate_int_encode(encoding, value)
            }
            TypeShape::Bytes(length) => {
                let len_write = self.generate_length_write(
                    LengthEncoding::resolve(*length),
                    &quote!((#value).0.len()),
                );

                quote! {
                    #len_write
                    writer.write_raw(&(#value).0);
                }
            }
            TypeShape::String(StringEncoding::Utf8, req) => {
                let len_write = self.generate_length_write(
                    LengthEncoding::resolve(req.length),
                    &quote!(text.len()),
                );

                quote! {{
                    let text: &str = AsRef::<str>::as_ref(#value);
                    #len_write
                    writer.write_raw(text.as_bytes());
                }}
            }
            TypeShape::String(StringEncoding::Utf16Le, req) => {
                let len_write = self.generate_length_write(
                    LengthEncoding::resolve_utf16_le(req.length),
                    &quote!(units),
                );
                let output_ty = self.rust().runtime().item(RuntimeItem::path(
                    self.codec().runtime_crate(),
                    "",
                    "BinaryOutput",
                ));

                quote! {{
                    let text: &str = AsRef::<str>::as_ref(#value);
                    let (units, ascii) = #output_ty::count_utf16_units(text);
                    #len_write
                    writer.write_utf16_le_body(text, units, ascii)?;
                }}
            }
            TypeShape::Nullable(inner) => {
                let inner_write = self.generate_encode(inner, &quote!(inner));

                quote! {
                    if let #std_some(inner) = #value {
                        writer.write_byte(1);
                        #inner_write
                    } else {
                        writer.write_byte(0);
                    }
                }
            }
            TypeShape::List(item, length) => {
                let len_write = self
                    .generate_length_write(LengthEncoding::resolve(*length), &quote!(items.len()));

                match ListEncoding::resolve(item) {
                    ListEncoding::PackedBool => quote! {{
                        let items: &[bool] = AsRef::<[bool]>::as_ref(#value);
                        #len_write
                        writer.write_bool_bits(items);
                    }},
                    ListEncoding::PackedNullableBool => quote! {{
                        let items: &[Option<bool>] = AsRef::<[Option<bool>]>::as_ref(#value);
                        #len_write
                        writer.write_nullable_bool_bits(items);
                    }},
                    ListEncoding::PresenceBitset => {
                        let TypeShape::Nullable(inner) = item.as_ref() else {
                            unreachable!("PresenceBitset is always Nullable");
                        };
                        let inner_write = self.generate_encode(inner, &quote!(inner));

                        quote! {{
                            let items: &[_] = AsRef::<[_]>::as_ref(#value);
                            #len_write
                            writer.write_presence_bits(items.len(), |index| items[index].is_some());
                            for inner in items.iter().flatten() {
                                #inner_write
                            }
                        }}
                    }
                    ListEncoding::Items => {
                        let item_write = self.generate_encode(item, &quote!(item));

                        quote! {{
                            let items: &[_] = AsRef::<[_]>::as_ref(#value);
                            #len_write
                            for item in items {
                                #item_write
                            }
                        }}
                    }
                }
            }
            TypeShape::Record {
                key,
                value: entry_value,
                length,
            } => {
                let len_write = self.generate_length_write(
                    LengthEncoding::resolve(*length),
                    &quote!(entries.len()),
                );
                let key_write = self.generate_encode(key, &quote!(key));
                let val_write = self.generate_encode(entry_value, &quote!(entry_value));

                quote! {{
                    let entries = #value;
                    #len_write
                    for (key, entry_value) in entries {
                        #key_write
                        #val_write
                    }
                }}
            }
            _ => unreachable!("only specialized shapes reach generate_specialized_encode"),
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
