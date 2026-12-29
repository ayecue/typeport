use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{IntEncoding, LengthEncoding, ListEncoding};
use typecast_rs::runtime::{TYPECAST_BORROW_DECODE, TYPECAST_DECODE, TYPECAST_VALIDATED_DECODE};
use typedef_rs::ToLiteral;
use typedef_rs::runtime::{
    STD_BTREE_MAP, STD_COW, STD_NONE, STD_OK, STD_RESULT, STD_SOME, STD_VEC, TYPEDEF_BYTES,
    TYPEDEF_VALIDATABLE, TYPEDEF_VALIDATION,
};
use typedef_schema::{NumberKind, StringEncoding, TypeShape};

use super::{BinaryTypeMapper, Form};
use crate::CodecRefTable;

impl BinaryTypeMapper<'_> {
    pub fn generate_validated_read(
        &self,
        shape: &TypeShape<'_>,
        position: Option<usize>,
        form: Form,
    ) -> TokenStream2 {
        if Self::needs_specialized_codec(shape) {
            return self.generate_specialized_read_root(shape, position, form);
        }

        if self.uses_local_codec(shape) {
            return self.generate_local_validated_read_root(shape, position, form);
        }

        let [
            typecast_borrow_decode,
            typecast_decode,
            typecast_validated_decode,
            typedef_validation,
        ] = self.rust.runtime().items([
            TYPECAST_BORROW_DECODE,
            TYPECAST_DECODE,
            TYPECAST_VALIDATED_DECODE,
            TYPEDEF_VALIDATION,
        ]);
        let codec = self.codec_items().codec;
        let is_borrowed_form = form == Form::Ref;
        let layout = self.string_layout(shape);

        if !self.validation.requires(shape) {
            let decode = if is_borrowed_form {
                quote!(#typecast_borrow_decode::<#codec>::decode_ref)
            } else {
                quote!(#typecast_decode::<#codec>::decode)
            };

            return match layout {
                Some(layout) => quote!(reader.with_string_layout(#layout, #decode)?),
                None => quote!(#decode(reader)?),
            };
        }

        let validation = self.validation.generate_validation(shape);
        let field_position = position.map(|position| {
            let position = position.to_literal();

            quote!(.map_err(|error| error.prepend_field_position(#position)))
        });
        let read = if is_borrowed_form {
            quote!(#typecast_borrow_decode::<#codec>::decode_ref_with_validation(
                reader,
                &VALIDATION
            ))
        } else {
            quote!(#typecast_validated_decode::<#codec>::decode_with_validation(
                reader,
                &VALIDATION
            ))
        };

        let read = match layout {
            Some(layout) => quote!(reader.with_string_layout(#layout, |reader| #read)),
            None => read,
        };

        quote! {{
            const VALIDATION: #typedef_validation = #validation;
            #read #field_position?
        }}
    }

    pub(crate) fn generate_length_read(&self, encoding: LengthEncoding) -> TokenStream2 {
        let CodecRefTable {
            error,
            decode_failure,
            ..
        } = self.codec_items();

        match encoding {
            LengthEncoding::Exact(expected) => {
                let expected = expected as usize;

                quote!(#expected)
            }
            LengthEncoding::FixedU8 { min } => {
                let min = min as usize;

                if min == 0 {
                    quote!(usize::from(reader.read_byte()?))
                } else {
                    quote!(usize::from(reader.read_byte()?) + #min)
                }
            }
            LengthEncoding::FixedU16 { min } => {
                let min = min as usize;

                if min == 0 {
                    quote!(usize::from(reader.read_fixed16()?))
                } else {
                    quote!(usize::from(reader.read_fixed16()?) + #min)
                }
            }
            LengthEncoding::OffsetVaruint { min } => {
                let min = min as usize;

                quote! {
                    reader
                        .read_length()?
                        .checked_add(#min)
                        .ok_or(#error::Decode(#decode_failure::IntegerOverflow))?
                }
            }
            LengthEncoding::Varuint => quote!(reader.read_length()?),
        }
    }

    pub(crate) fn generate_int_read(
        &self,
        kind: NumberKind,
        encoding: IntEncoding,
    ) -> TokenStream2 {
        let CodecRefTable {
            error,
            decode_failure,
            ..
        } = self.codec_items();
        let ty = self.map_number(kind);

        match encoding {
            IntEncoding::Constant(value) => {
                quote!(#ty::try_from(#value).expect("constant in range"))
            }
            IntEncoding::FixedU8 { min } => {
                if min == 0 {
                    quote! {
                        #ty::try_from(i128::from(reader.read_byte()?))
                            .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                    }
                } else {
                    quote! {
                        #ty::try_from(i128::from(reader.read_byte()?) + #min)
                            .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                    }
                }
            }
            IntEncoding::FixedU16 { min } => {
                if min == 0 {
                    quote! {
                        #ty::try_from(i128::from(reader.read_fixed16()?))
                            .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                    }
                } else {
                    quote! {
                        #ty::try_from(i128::from(reader.read_fixed16()?) + #min)
                            .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                    }
                }
            }
            IntEncoding::UnsignedVarint { min } => {
                if min == 0 {
                    quote! {
                        #ty::try_from(i128::from(reader.read_varuint()?))
                            .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                    }
                } else {
                    quote! {
                        #ty::try_from(i128::from(reader.read_varuint()?) + #min)
                            .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                    }
                }
            }
            IntEncoding::NegatedVarint { max } => quote! {
                #ty::try_from(#max - i128::from(reader.read_varuint()?))
                    .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
            },
            IntEncoding::FixedI8
            | IntEncoding::Fixed32
            | IntEncoding::Fixed64
            | IntEncoding::F32
            | IntEncoding::F64
            | IntEncoding::ZigzagVarint => {
                unreachable!("non-specialized int uses standard decode")
            }
        }
    }

    fn generate_specialized_read_root(
        &self,
        shape: &TypeShape<'_>,
        position: Option<usize>,
        form: Form,
    ) -> TokenStream2 {
        let [std_ok, std_result, typedef_validation] =
            self.rust
                .runtime()
                .items([STD_OK, STD_RESULT, TYPEDEF_VALIDATION]);
        let CodecRefTable { reader, error, .. } = self.codec_items();
        let lifetime = if form == Form::Ref {
            quote!('a)
        } else {
            quote!('_)
        };
        let requires = self.validation.requires(shape);
        let validation_const = requires.then(|| {
            let validation = self.validation.generate_validation(shape);

            quote!(const VALIDATION: &#typedef_validation = &#validation;)
        });
        let val_arg = requires.then(|| quote!(VALIDATION));
        let body = self.generate_specialized_read(shape, val_arg.as_ref(), form);

        match position {
            Some(position) if requires => {
                let position = position.to_literal();

                quote! {{
                    #validation_const
                    (|reader: &mut #reader<#lifetime>| -> #std_result<_, #error> {
                        #std_ok(#body)
                    })(reader)
                    .map_err(|error| error.prepend_field_position(#position))?
                }}
            }
            _ => quote! {{
                #validation_const
                #body
            }},
        }
    }

    fn generate_specialized_read(
        &self,
        shape: &TypeShape<'_>,
        validation: Option<&TokenStream2>,
        form: Form,
    ) -> TokenStream2 {
        let [
            std_some,
            std_none,
            std_vec,
            std_btree_map,
            std_cow,
            typedef_bytes,
            typedef_validatable,
        ] = self.rust.runtime().items([
            STD_SOME,
            STD_NONE,
            STD_VEC,
            STD_BTREE_MAP,
            STD_COW,
            TYPEDEF_BYTES,
            TYPEDEF_VALIDATABLE,
        ]);
        let CodecRefTable {
            reader: reader_type,
            ..
        } = self.codec_items();

        if !Self::needs_specialized_codec(shape) {
            return match validation {
                Some(validation) => {
                    let res = self.generate_result_with_validation(shape, validation, form);

                    quote!(#res?)
                }
                None => self.generate_local_read(shape, form),
            };
        }

        match shape {
            TypeShape::Number(kind, bounds) => {
                let encoding = IntEncoding::resolve(*kind, bounds);
                let read = self.generate_int_read(*kind, encoding);

                match validation {
                    Some(validation) if !matches!(encoding, IntEncoding::Constant(_)) => quote! {{
                        let value = #read;
                        if reader.validates() {
                            #typedef_validatable::validate(&value, #validation)?;
                        }
                        value
                    }},
                    _ => read,
                }
            }
            TypeShape::Bytes(length) => {
                let len_read = self.generate_length_read(LengthEncoding::resolve(*length));
                let verify = validation.map(|v| {
                    quote! {
                        if reader.validates() {
                            #v.verify_length(length)?;
                        }
                    }
                });
                let finish = if form == Form::Ref {
                    quote!(reader.read_bytes_with_len(length)?)
                } else {
                    quote!(#typedef_bytes(reader.read_bytes_with_len(length)?.to_vec()))
                };

                quote! {{
                    let length = #len_read;
                    #verify
                    #finish
                }}
            }
            TypeShape::String(StringEncoding::Utf8, req) => {
                let len_read = self.generate_length_read(LengthEncoding::resolve(req.length));
                let verify = validation.map(|v| {
                    quote! {
                        if reader.validates() {
                            #v.verify_length(length)?;
                        }
                    }
                });
                let verify_pattern = validation.map(|v| {
                    quote! {
                        if reader.validates() {
                            #v.verify_pattern(bytes)?;
                        }
                    }
                });
                let finish = match form {
                    Form::Ref => quote!(#reader_type::decode_utf8(bytes)?),
                    Form::Reference => {
                        quote!(#std_cow::Owned(#reader_type::decode_utf8(bytes)?.to_owned()))
                    }
                    Form::Value => quote!(#reader_type::decode_utf8(bytes)?.to_owned()),
                };

                quote! {{
                    let length = #len_read;
                    #verify
                    let bytes = reader.take(length)?;
                    #verify_pattern
                    #finish
                }}
            }
            TypeShape::String(StringEncoding::Utf16Le, req) => {
                let len_read =
                    self.generate_length_read(LengthEncoding::resolve_utf16_le(req.length));
                let verify = validation.map(|v| {
                    quote! {
                        if reader.validates() {
                            #typedef_validatable::validate(&value, #v)?;
                        }
                    }
                });
                let finish = match form {
                    Form::Ref | Form::Reference => quote!(#std_cow::Owned(value)),
                    Form::Value => quote!(value),
                };

                quote! {{
                    let units = #len_read;
                    let value = reader.read_utf16_le_with_units(units)?;
                    #verify
                    #finish
                }}
            }
            TypeShape::Nullable(inner) => {
                let inner_read = self.generate_specialized_read(inner, validation, form);

                quote! {
                    if reader.read_bool()? {
                        #std_some(#inner_read)
                    } else {
                        #std_none
                    }
                }
            }
            TypeShape::List(item, length) => {
                let len_read = self.generate_length_read(LengthEncoding::resolve(*length));
                let verify_len = validation.map(|v| {
                    quote! {
                        if reader.validates() {
                            #v.verify_length(length)?;
                        }
                    }
                });
                let wrap = |expr: TokenStream2| {
                    if form == Form::Reference {
                        quote!(#std_cow::Owned(#expr))
                    } else {
                        expr
                    }
                };

                match ListEncoding::resolve(item) {
                    ListEncoding::PackedBool => {
                        let body = wrap(quote!(reader.read_bool_bits(length)?));

                        quote! {{
                            let length = #len_read;
                            #verify_len
                            #body
                        }}
                    }
                    ListEncoding::PackedNullableBool => {
                        let body = wrap(quote!(reader.read_nullable_bool_bits(length)?));

                        quote! {{
                            let length = #len_read;
                            #verify_len
                            #body
                        }}
                    }
                    ListEncoding::PresenceBitset => {
                        let TypeShape::Nullable(inner) = item.as_ref() else {
                            unreachable!("PresenceBitset is always Nullable");
                        };
                        let item_val_decl =
                            validation.map(|v| quote!(let item_validation = #v.item();));
                        let item_read = match validation {
                            Some(_) => {
                                let inner_form = if form == Form::Reference {
                                    Form::Value
                                } else {
                                    form
                                };

                                self.generate_specialized_item_at(
                                    inner,
                                    &quote!(item_validation),
                                    &quote!(index),
                                    inner_form,
                                )
                            }
                            None => {
                                let inner_form = if form == Form::Reference {
                                    Form::Value
                                } else {
                                    form
                                };

                                self.generate_specialized_read(inner, None, inner_form)
                            }
                        };
                        let body = wrap(quote!(items));

                        quote! {{
                            let length = #len_read;
                            #verify_len
                            #item_val_decl
                            let bits = reader.read_presence_bits(length)?;
                            let mut items = #std_vec::with_capacity(length);
                            for index in 0..length {
                                if (bits[index >> 3] & (1 << (index & 7))) != 0 {
                                    items.push(#std_some(#item_read));
                                } else {
                                    items.push(#std_none);
                                }
                            }
                            #body
                        }}
                    }
                    ListEncoding::Items => {
                        let item_val_decl =
                            validation.map(|v| quote!(let item_validation = #v.item();));
                        let inner_form = if form == Form::Reference {
                            Form::Value
                        } else {
                            form
                        };
                        let item_read = match validation {
                            Some(_) => self.generate_specialized_item_at(
                                item,
                                &quote!(item_validation),
                                &quote!(index),
                                inner_form,
                            ),
                            None => self.generate_specialized_read(item, None, inner_form),
                        };
                        let body = wrap(quote!(items));

                        quote! {{
                            let length = #len_read;
                            #verify_len
                            #item_val_decl
                            let mut items = #std_vec::with_capacity(length.min(reader.unread_len()));
                            for index in 0..length {
                                items.push(#item_read);
                            }
                            #body
                        }}
                    }
                }
            }
            TypeShape::Record { key, value, length } => {
                let len_read = self.generate_length_read(LengthEncoding::resolve(*length));
                let verify_len = validation.map(|v| {
                    quote! {
                        if reader.validates() {
                            #v.verify_length(length)?;
                        }
                    }
                });
                let pair_val_decl = validation.map(
                    |v| quote!(let (key_validation, value_validation) = (#v.key(), #v.value());),
                );
                let inner_form = if form == Form::Reference {
                    Form::Value
                } else {
                    form
                };
                let (read_key, read_val) = match validation {
                    Some(_) => (
                        self.generate_specialized_item_at(
                            key,
                            &quote!(key_validation),
                            &quote!(index),
                            inner_form,
                        ),
                        self.generate_specialized_item_at(
                            value,
                            &quote!(value_validation),
                            &quote!(index),
                            inner_form,
                        ),
                    ),
                    None => (
                        self.generate_specialized_read(key, None, inner_form),
                        self.generate_specialized_read(value, None, inner_form),
                    ),
                };

                quote! {{
                    let length = #len_read;
                    #verify_len
                    #pair_val_decl
                    let mut entries = #std_btree_map::new();
                    for index in 0..length {
                        let key = #read_key;
                        let value = #read_val;
                        entries.insert(key, value);
                    }
                    entries
                }}
            }
            _ => unreachable!("only specialized shapes reach generate_specialized_read"),
        }
    }

    fn generate_specialized_item_at(
        &self,
        shape: &TypeShape<'_>,
        validation: &TokenStream2,
        position: &TokenStream2,
        form: Form,
    ) -> TokenStream2 {
        let [std_ok, std_result] = self.rust.runtime().items([STD_OK, STD_RESULT]);
        let CodecRefTable { reader, error, .. } = self.codec_items();
        let lifetime = if form == Form::Ref {
            quote!('a)
        } else {
            quote!('_)
        };
        let body = self.generate_specialized_read(shape, Some(validation), form);

        quote! {
            (|reader: &mut #reader<#lifetime>| -> #std_result<_, #error> {
                let item = #body;
                #std_ok(item)
            })(reader)
            .map_err(|error| error.prepend_field_position(#position))?
        }
    }

    fn generate_local_validated_read_root(
        &self,
        shape: &TypeShape<'_>,
        position: Option<usize>,
        form: Form,
    ) -> TokenStream2 {
        if !self.validation.requires(shape) {
            return self.generate_local_read(shape, form);
        }

        let typedef_validation = self.rust.runtime().item(TYPEDEF_VALIDATION);
        let validation = self.validation.generate_validation(shape);
        let read = match position {
            Some(position) => {
                let position = position.to_literal();

                self.generate_local_read_at(shape, &quote!(VALIDATION), &quote!(#position), form)
            }
            None => self.generate_local_read_with_validation(shape, &quote!(VALIDATION), form),
        };

        quote! {{
            const VALIDATION: &#typedef_validation = &#validation;
            #read
        }}
    }

    fn generate_local_read(&self, shape: &TypeShape<'_>, form: Form) -> TokenStream2 {
        if !self.uses_local_codec(shape) {
            return self.generate_validated_read(shape, None, form);
        }

        let [std_some, std_none, std_vec, std_btree_map] =
            self.rust
                .runtime()
                .items([STD_SOME, STD_NONE, STD_VEC, STD_BTREE_MAP]);

        match shape {
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name)
                if self.is_local_declaration(name) =>
            {
                let codec = Self::format_codec_ident(name);

                if form == Form::Ref {
                    quote!(#codec::decode_ref(reader)?)
                } else {
                    quote!(#codec::decode(reader)?)
                }
            }
            TypeShape::Nullable(inner) => {
                let read = self.generate_local_read(inner, form);

                quote! {
                    if reader.read_bool()? {
                        #std_some(#read)
                    } else {
                        #std_none
                    }
                }
            }
            TypeShape::List(item, _) => {
                let read_item = self.generate_local_read(item, form);

                quote! {{
                    let (length, capacity) = reader.read_length_and_capacity()?;
                    let mut items = #std_vec::with_capacity(capacity);
                    for _ in 0..length {
                        items.push(#read_item);
                    }
                    items
                }}
            }
            TypeShape::Record { key, value, .. } => {
                let read_key = self.generate_local_read(key, form);
                let read_value = self.generate_local_read(value, form);

                quote! {{
                    let (length, _) = reader.read_length_and_capacity()?;
                    let mut entries = #std_btree_map::new();
                    for _ in 0..length {
                        let key = #read_key;
                        let value = #read_value;
                        entries.insert(key, value);
                    }
                    entries
                }}
            }
            _ => unreachable!("uses_local_codec only matches local declarations and containers"),
        }
    }

    /// Prepends `position` to the position of a validation error.
    fn generate_local_read_at(
        &self,
        shape: &TypeShape<'_>,
        validation: &TokenStream2,
        position: &TokenStream2,
        form: Form,
    ) -> TokenStream2 {
        let result = if self.is_local_container(shape) {
            let [std_ok, std_result] = self.rust.runtime().items([STD_OK, STD_RESULT]);
            let CodecRefTable { reader, error, .. } = self.codec_items();
            let lifetime = if form == Form::Ref {
                quote!('a)
            } else {
                quote!('_)
            };
            let read = self.generate_local_read_with_validation(shape, validation, form);

            quote! {
                (|reader: &mut #reader<#lifetime>| -> #std_result<_, #error> {
                    #std_ok(#read)
                })(reader)
            }
        } else {
            self.generate_result_with_validation(shape, validation, form)
        };

        quote!(#result.map_err(|error| error.prepend_field_position(#position))?)
    }

    fn is_local_container(&self, shape: &TypeShape<'_>) -> bool {
        self.uses_local_codec(shape)
            && matches!(
                shape,
                TypeShape::Nullable(_) | TypeShape::List(..) | TypeShape::Record { .. }
            )
    }

    /// Reads a declared type or a value without local types into a `Result`.
    fn generate_result_with_validation(
        &self,
        shape: &TypeShape<'_>,
        validation: &TokenStream2,
        form: Form,
    ) -> TokenStream2 {
        if let TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) =
            shape
            && self.is_local_declaration(name)
        {
            let codec = Self::format_codec_ident(name);

            return if form == Form::Ref {
                quote!(#codec::decode_ref_with_validation(reader, #validation))
            } else {
                quote!(#codec::decode_with_validation(reader, #validation))
            };
        }

        let [typecast_borrow_decode, typecast_validated_decode] = self
            .rust
            .runtime()
            .items([TYPECAST_BORROW_DECODE, TYPECAST_VALIDATED_DECODE]);
        let codec = self.codec_items().codec;
        let read = if form == Form::Ref {
            quote!(#typecast_borrow_decode::<#codec>::decode_ref_with_validation(reader, #validation))
        } else {
            quote!(#typecast_validated_decode::<#codec>::decode_with_validation(reader, #validation))
        };

        match self.string_layout(shape) {
            Some(layout) => quote!(reader.with_string_layout(#layout, |reader| #read)),
            None => read,
        }
    }

    fn generate_local_read_with_validation(
        &self,
        shape: &TypeShape<'_>,
        validation: &TokenStream2,
        form: Form,
    ) -> TokenStream2 {
        if !self.is_local_container(shape) {
            let result = self.generate_result_with_validation(shape, validation, form);

            return quote!(#result?);
        }

        let [std_some, std_none, std_vec, std_btree_map] =
            self.rust
                .runtime()
                .items([STD_SOME, STD_NONE, STD_VEC, STD_BTREE_MAP]);
        let index = quote!(index);

        match shape {
            TypeShape::Nullable(inner) => {
                let read = self.generate_local_read_with_validation(inner, validation, form);

                quote! {
                    if reader.read_bool()? {
                        #std_some(#read)
                    } else {
                        #std_none
                    }
                }
            }
            TypeShape::List(item, _) => {
                let read_item =
                    self.generate_local_read_at(item, &quote!(item_validation), &index, form);

                quote! {{
                    let (length, capacity) = reader.read_length_and_capacity()?;
                    if reader.validates() {
                        #validation.verify_length(length)?;
                    }
                    let item_validation = #validation.item();
                    let mut items = #std_vec::with_capacity(capacity);
                    for index in 0..length {
                        items.push(#read_item);
                    }
                    items
                }}
            }
            TypeShape::Record { key, value, .. } => {
                let read_key =
                    self.generate_local_read_at(key, &quote!(key_validation), &index, form);
                let read_value =
                    self.generate_local_read_at(value, &quote!(value_validation), &index, form);

                quote! {{
                    let (length, _) = reader.read_length_and_capacity()?;
                    if reader.validates() {
                        #validation.verify_length(length)?;
                    }
                    let (key_validation, value_validation) =
                        (#validation.key(), #validation.value());
                    let mut entries = #std_btree_map::new();
                    for index in 0..length {
                        let key = #read_key;
                        let value = #read_value;
                        entries.insert(key, value);
                    }
                    entries
                }}
            }
            _ => unreachable!("local containers are nullable values, lists and records"),
        }
    }
}
