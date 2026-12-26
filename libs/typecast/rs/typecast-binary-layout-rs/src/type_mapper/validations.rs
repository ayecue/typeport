use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::{TYPECAST_BORROW_DECODE, TYPECAST_DECODE, TYPECAST_VALIDATED_DECODE};
use typedef_rs::ToLiteral;
use typedef_rs::runtime::{
    STD_BTREE_MAP, STD_NONE, STD_OK, STD_RESULT, STD_SOME, STD_VEC, TYPEDEF_VALIDATION,
};
use typedef_schema::TypeShape;

use super::{BinaryTypeMapper, Form};
use crate::CodecRefTable;

impl BinaryTypeMapper<'_> {
    pub fn generate_validated_read(
        &self,
        shape: &TypeShape<'_>,
        position: Option<usize>,
        form: Form,
    ) -> TokenStream2 {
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
