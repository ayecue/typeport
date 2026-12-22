use quote::ToTokens;
use syn::File;
use syn::visit_mut::VisitMut;

use super::super::AllowanceSet;

pub fn allow(file: File) -> String {
    let mut file = file;

    AllowanceSet::default().visit_file_mut(&mut file);

    file.to_token_stream().to_string()
}

pub fn parse_float(text: &str) -> syn::LitFloat {
    syn::parse_str(text).expect("a float literal")
}
