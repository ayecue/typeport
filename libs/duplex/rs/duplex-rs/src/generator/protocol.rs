use duplex_protocol::{Plan, Role, Status};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout_rs::{BinaryCodec, BinaryTypeMapper};
use typecast_binary_rs::Binary;
use typedef_rs::RustDeclarationBuilder;

use super::Generator;
use crate::BindingError;
use crate::protocol::ProtocolBuilder;

#[cfg(test)]
#[path = "tests/protocol.rs"]
mod tests;

impl<'a> Generator<'a> {
    pub fn generate_protocol(&self, role: Role) -> Result<TokenStream2, BindingError> {
        let plan = Plan::new(self.major);
        let latest_minor = self.major.latest();
        let Some(protocol) = &plan.protocol else {
            return Err(BindingError::NoProtocol(latest_minor.version));
        };

        if *latest_minor.definition.status() == Status::Unavailable {
            return Err(BindingError::Unavailable(latest_minor.version));
        }

        plan.verify_import_minors()?;

        let runtime = self.create_runtime();
        let type_mapper =
            BinaryTypeMapper::new(&Binary, &plan.layout, None, &runtime).with_imports(self.imports);
        let protocol_builder = ProtocolBuilder::new(
            protocol.select_role(role),
            &type_mapper,
            Self::list_declaration_names(&type_mapper),
        );

        let declarations = Self::generate_declarations(&type_mapper);
        let bindings = protocol_builder.generate();
        let patterns = type_mapper.validation().generate_pattern_tables();

        Ok(Self::generate_module(
            &runtime,
            role,
            &quote! {
                #declarations
                #bindings
                #patterns
            },
        ))
    }

    fn list_declaration_names<'p>(types: &'p BinaryTypeMapper<'p>) -> Vec<String> {
        let codec = BinaryCodec::new(types);

        RustDeclarationBuilder::new(types.rust(), types.validation())
            .with_codec(&codec)
            .list_declared_names()
    }

    fn generate_declarations<'p>(types: &'p BinaryTypeMapper<'p>) -> TokenStream2 {
        let codec = BinaryCodec::new(types);

        RustDeclarationBuilder::new(types.rust(), types.validation())
            .with_codec(&codec)
            .generate_declarations()
    }
}
