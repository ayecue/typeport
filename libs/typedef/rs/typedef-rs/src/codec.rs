use proc_macro2::TokenStream;
use typedef_schema::TypeDeclaration;

pub trait RustCodec {
    /// The minimum contract for this codec's generated calls, when newer than the default.
    fn runtime_marker(&self, _krate: &str) -> Option<&'static str> {
        None
    }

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
