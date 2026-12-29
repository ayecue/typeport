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
            "as" | "async" | "await" | "break" | "const" | "continue" | "dyn" | "else" | "enum"
            | "extern" | "false" | "fn" | "for" | "if" | "impl" | "in" | "let" | "loop"
            | "match" | "mod" | "move" | "mut" | "pub" | "ref" | "return" | "static" | "struct"
            | "trait" | "true" | "type" | "unsafe" | "use" | "where" | "while" | "abstract"
            | "become" | "box" | "do" | "final" | "gen" | "macro" | "override" | "priv" | "try"
            | "typeof" | "unsized" | "virtual" | "yield" => Ident::new_raw(self, Span::call_site()),
            _ if !self.is_empty()
                && self.bytes().enumerate().all(|(index, byte)| {
                    byte == b'_'
                        || byte.is_ascii_alphabetic()
                        || (index > 0 && byte.is_ascii_digit())
                }) =>
            {
                Ident::new(self, Span::call_site())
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
        // `reader` and `field_reader` must remain distinct.
        format_ident!("field_{}", Name::from_snake(self).to_snake())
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
