use proc_macro2::TokenStream;
use quote::quote;
use typedef_schema::{Field, OverlayChange, TypeDeclaration};

use super::RustDeclarationBuilder;
use crate::runtime::{STD_NONE, STD_SOME};
use crate::type_mapper::names::RustIdent;

impl<'s> RustDeclarationBuilder<'_, 's> {
    pub(super) fn generate_overlay_apply(
        &self,
        overlay: &TypeDeclaration,
        original: &'s TypeDeclaration,
    ) -> TokenStream {
        let schema = self.types.schema();
        let (overlay_ident, original_ident) = (
            overlay.name.to_pascal_ident(),
            original.name.to_pascal_ident(),
        );
        let values = schema
            .resolve_struct_fields(original)
            .into_iter()
            .map(|field| {
                let ident = field.name.to_snake_ident();
                let value = self.generate_overlay_value(field);

                quote!(#ident: #value)
            });

        quote! {
            impl #overlay_ident {
                #[must_use]
                pub fn apply(&self, original: &#original_ident) -> #original_ident {
                    #original_ident { #(#values),* }
                }
            }
        }
    }

    fn generate_overlay_value(&self, field: &Field) -> TokenStream {
        let [std_some, std_none] = self.types.runtime().items([STD_SOME, STD_NONE]);
        let schema = self.types.schema();
        let ident = field.name.to_snake_ident();
        let copy = self
            .types
            .resolve_derives(&schema.resolve_shape(&field.ty))
            .copy;
        let (overlay, original) = if copy {
            (quote!(self.#ident), quote!(original.#ident))
        } else {
            (quote!(self.#ident.clone()), quote!(original.#ident.clone()))
        };
        let base = quote!(#original.unwrap_or_default());

        if field.flatten {
            return quote!(self.#ident.apply(&original.#ident));
        }

        match (
            schema.resolve_overlay_change(field),
            field.optional,
            field.ty.is_nullable(),
        ) {
            (OverlayChange::Replace, false, _) if copy => quote!(#overlay.unwrap_or(#original)),
            (OverlayChange::Replace, true, _) if copy => quote!(#overlay.or(#original)),
            (OverlayChange::Replace, false, _) => quote!(#overlay.unwrap_or_else(|| #original)),
            (OverlayChange::Replace, true, _) => quote!(#overlay.or_else(|| #original)),
            (OverlayChange::MergeEntries, ..) => quote! {{
                let mut entries = #original;

                entries.extend(#overlay.into_iter().flatten());

                entries
            }},
            (OverlayChange::Apply(_), false, false) => quote! {
                match &self.#ident {
                    #std_some(overlay) => overlay.apply(&original.#ident),
                    #std_none => #original,
                }
            },
            (OverlayChange::Apply(_), false, true) => quote! {
                match &self.#ident {
                    #std_some(#std_some(overlay)) => {
                        #std_some(overlay.apply(&#base))
                    }
                    #std_some(#std_none) => #std_none,
                    #std_none => #original,
                }
            },
            (OverlayChange::Apply(_), true, _) => quote! {
                match &self.#ident {
                    #std_some(overlay) => #std_some(overlay.apply(&#base)),
                    #std_none => #original,
                }
            },
        }
    }
}
