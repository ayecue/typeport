use proc_macro2::TokenStream;
use typedef_schema::TypeDeclaration;

pub trait RustCodec {
    fn generate_type_items(&self, declaration: &TypeDeclaration) -> TokenStream;

    /// The runtime crates the codec's items call, each of which generated code checks for its contract marker.
    fn list_runtime_crates(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Excludes implementations.
    fn list_declared_names(&self, _declaration: &TypeDeclaration) -> Vec<String> {
        Vec::new()
    }
}
