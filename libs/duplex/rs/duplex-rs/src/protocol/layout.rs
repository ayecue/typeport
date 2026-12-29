use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::TYPECAST_STRING_LAYOUT;
use typedef_schema::TypeShape;

use super::ProtocolBuilder;

impl<'a> ProtocolBuilder<'a> {
    pub(super) fn generate_string_layouts(
        &self,
        shapes: &[(&str, Option<&TypeShape<'_>>)],
    ) -> TokenStream2 {
        let items = shapes.iter().filter_map(|(name, shape)| {
            let layout = self.type_mapper.string_layout((*shape)?)?;
            let layout_type = self
                .type_mapper
                .rust()
                .runtime()
                .item(TYPECAST_STRING_LAYOUT);
            let name = quote::format_ident!("{}_LAYOUT", name.to_ascii_uppercase());

            Some(quote!(const #name: &'static #layout_type = #layout;))
        });

        quote!(#(#items)*)
    }
}
