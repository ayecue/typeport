use syn::Ident;
use typedef_rs::RustIdent;
use typedef_schema::Name;

pub trait RefIdent {
    fn to_ref_ident(&self) -> Ident;
}

impl RefIdent for str {
    fn to_ref_ident(&self) -> Ident {
        format!("{}Ref", Name::from_pascal(self).to_pascal()).to_ident()
    }
}
