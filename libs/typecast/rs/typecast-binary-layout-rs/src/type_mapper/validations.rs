use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::{TYPECAST_BORROW_DECODE, TYPECAST_DECODE, TYPECAST_VALIDATED_DECODE};
use typedef_rs::ToLiteral;
use typedef_rs::runtime::TYPEDEF_VALIDATION;
use typedef_schema::TypeShape;

use super::{BinaryTypeMapper, Form};

impl BinaryTypeMapper<'_> {
    pub fn generate_validated_read(
        &self,
        shape: &TypeShape<'_>,
        position: Option<usize>,
        form: Form,
    ) -> TokenStream2 {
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
}
