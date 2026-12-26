use duplex_protocol::{MessagePlan, Plan, ProtocolPlan, Role};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::Path;
use typecast_binary_layout_rs::BinaryTypeMapper;
use typecast_binary_rs::Binary;
use typedef_rs::{ImportModuleTable, RuntimeImportTable, RustIdent};

pub(crate) struct Side<'a> {
    pub(super) protocol: &'a ProtocolPlan<'a>,
    pub(super) path: &'a Path,
    pub(super) types: BinaryTypeMapper<'a>,
}

impl<'a> Side<'a> {
    pub fn new(
        plan: &'a Plan<'a>,
        path: &'a Path,
        imports: &'a ImportModuleTable,
        runtime: &'a RuntimeImportTable,
    ) -> Option<Self> {
        Some(Self {
            protocol: plan.protocol.as_ref()?,
            path,
            types: BinaryTypeMapper::new(&Binary, &plan.layout, Some(path), runtime)
                .with_imports(imports),
        })
    }

    pub(super) fn generate_peer(&self, role: Role) -> TokenStream2 {
        let path = self.path;
        let peer = self
            .protocol
            .protocol
            .find_peer(role)
            .name
            .to_pascal_ident();

        quote!(#path::#peer)
    }

    pub(super) fn generate_message_type(&self, plan: &MessagePlan<'_>) -> TokenStream2 {
        let path = self.path;
        let ident = plan.message.name.to_pascal_ident();

        if BinaryTypeMapper::has_borrowed_fields(&plan.body) {
            quote!(#path::#ident<'static>)
        } else {
            quote!(#path::#ident)
        }
    }
}
