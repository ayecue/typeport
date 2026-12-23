use proc_macro2::TokenStream;
use quote::quote;
use typecast_rs::runtime::{TYPECAST_ENCODE, TYPECAST_STRING_LAYOUT};
use typedef_schema::{StringEncoding, TypeShape};

use super::BinaryTypeMapper;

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
        let encode = self.rust().runtime().item(TYPECAST_ENCODE);
        let codec = self.codec_items().codec;
        let write = quote!(#encode::<#codec>::encode(#value, writer));
        match self.string_layout(shape) {
            Some(layout) => quote!(writer.with_string_layout(#layout, |writer| #write)?;),
            None => quote!(#write?;),
        }
    }
}
