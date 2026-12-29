use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::{TagPlan, TagWidth, TagWidthTransition};
use typedef_rs::ToLiteral;

pub(crate) struct TagCodec;

impl TagCodec {
    /// Generates write statement(s) for a union/enum tag expression `ordinal_expr` (of type `u32`).
    pub(crate) fn generate_write(tag: &TagPlan, ordinal_expr: &TokenStream2) -> TokenStream2 {
        if let Some(width) = tag.constant_width() {
            return Self::write_width(width, ordinal_expr);
        }

        Self::build_write_chain(&tag.widths, ordinal_expr)
    }

    fn build_write_chain(
        transitions: &[TagWidthTransition],
        ordinal_expr: &TokenStream2,
    ) -> TokenStream2 {
        let Some((first, rest)) = transitions.split_first() else {
            return TokenStream2::new();
        };

        if rest.is_empty() {
            return Self::write_width(first.width, ordinal_expr);
        }

        let next_since = rest[0].since.to_literal();
        let lower = Self::write_width(first.width, ordinal_expr);
        let upper = Self::build_write_chain(rest, ordinal_expr);

        quote! {
            if writer.minor() < #next_since {
                #lower
            } else {
                #upper
            }
        }
    }

    /// Generates a `u32` expression reading a tag from `reader` according to `tag`.
    pub(crate) fn generate_read(tag: &TagPlan) -> TokenStream2 {
        if let Some(width) = tag.constant_width() {
            return Self::read_width(width);
        }

        Self::build_read_chain(&tag.widths)
    }

    fn build_read_chain(transitions: &[TagWidthTransition]) -> TokenStream2 {
        let Some((first, rest)) = transitions.split_first() else {
            return quote!(0u32);
        };

        if rest.is_empty() {
            return Self::read_width(first.width);
        }

        let next_since = rest[0].since.to_literal();
        let lower = Self::read_width(first.width);
        let upper = Self::build_read_chain(rest);

        quote! {
            if reader.minor() < #next_since {
                #lower
            } else {
                #upper
            }
        }
    }

    fn write_width(width: TagWidth, ordinal_expr: &TokenStream2) -> TokenStream2 {
        match width {
            TagWidth::Zero => TokenStream2::new(),
            TagWidth::U8 => quote!(writer.write_byte(u32::to_le_bytes(#ordinal_expr)[0]);),
            TagWidth::U16 => quote! {
                writer.write_fixed16(u16::from_le_bytes({
                    let bytes = u32::to_le_bytes(#ordinal_expr);
                    [bytes[0], bytes[1]]
                }));
            },
            TagWidth::U32 => quote!(writer.write_fixed32(#ordinal_expr);),
        }
    }

    fn read_width(width: TagWidth) -> TokenStream2 {
        match width {
            TagWidth::Zero => quote!(0u32),
            TagWidth::U8 => quote!(u32::from(reader.read_byte()?)),
            TagWidth::U16 => quote!(u32::from(reader.read_fixed16()?)),
            TagWidth::U32 => quote!(reader.read_fixed32()?),
        }
    }
}
