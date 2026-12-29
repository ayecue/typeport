use duplex_protocol::Symbol;
use syn::Ident;
use typedef_rs::RustIdent;

#[cfg(test)]
#[path = "tests/names.rs"]
mod tests;

pub trait SymbolIdent {
    fn to_pascal_ident(self) -> Ident;

    fn to_snake_ident(self) -> Ident;
}

impl SymbolIdent for Symbol<'_> {
    fn to_pascal_ident(self) -> Ident {
        self.to_pascal().to_ident()
    }

    fn to_snake_ident(self) -> Ident {
        self.name().to_snake().to_ident()
    }
}
