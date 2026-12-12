use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::Ident;
use typedef_schema::{DocumentationRef, Name};

pub trait RustIdent {
    fn to_ident(&self) -> Ident;

    fn to_pascal_ident(&self) -> Ident;

    fn to_snake_ident(&self) -> Ident;

    /// Avoids codec parameters and locals with the same name.
    fn to_binding_ident(&self) -> Ident;
}

impl RustIdent for str {
    fn to_ident(&self) -> Ident {
        match self {
            "self" | "Self" | "crate" | "super" => {
                Ident::new(&format!("{self}_"), Span::call_site())
            }
            _ => syn::parse_str::<Ident>(self)
                .unwrap_or_else(|_| Ident::new_raw(self, Span::call_site())),
        }
    }

    fn to_pascal_ident(&self) -> Ident {
        Name::from_pascal(self).to_pascal().to_ident()
    }

    fn to_snake_ident(&self) -> Ident {
        Name::from_snake(self).to_snake().to_ident()
    }

    fn to_binding_ident(&self) -> Ident {
        match self {
            "reader" | "writer" | "validation" | "flags" => format_ident!("field_{}", self),
            _ => self.to_snake_ident(),
        }
    }
}

pub trait RustDocumentation {
    fn to_doc_attributes(&self) -> TokenStream;
}

impl RustDocumentation for DocumentationRef {
    fn to_doc_attributes(&self) -> TokenStream {
        let lines = self.lines().iter().map(|line| format!(" {line}"));

        quote! { #(#[doc = #lines])* }
    }
}
