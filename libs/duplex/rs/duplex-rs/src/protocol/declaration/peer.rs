use duplex_protocol::Role;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::runtime::{STD_DURATION, STD_NONE, STD_OPTION};
use typedef_rs::{RustDocumentation, RustIdent};

use crate::protocol::ProtocolBuilder;
use crate::runtime::{
    CLIENT_SIDE, DUPLEX_MESSAGE, DUPLEX_MESSAGE_REQUIREMENT_TABLE, DUPLEX_PEER, PROVIDER_SIDE,
};

impl<'a> ProtocolBuilder<'a> {
    pub(in crate::protocol) fn generate_peer(&self, role: Role) -> TokenStream2 {
        let [
            duplex_peer,
            duplex_message_requirement_table,
            std_option,
            std_duration,
        ] = self.type_mapper.rust().runtime().items([
            DUPLEX_PEER,
            DUPLEX_MESSAGE_REQUIREMENT_TABLE,
            STD_OPTION,
            STD_DURATION,
        ]);
        let protocol = self.plan.protocol();
        let peer = protocol.find_peer(role);
        let docs = peer.docs.to_doc_attributes();
        let ident = peer.name.to_pascal_ident();
        let protocol_ident = protocol.name.to_pascal_ident();
        let remote_ident = protocol
            .find_peer(role.remote_role())
            .name
            .to_pascal_ident();
        let side = self.type_mapper.rust().runtime().item(match role {
            Role::Client => CLIENT_SIDE,
            Role::Provider => PROVIDER_SIDE,
        });
        let (sends, timeouts) = self.generate_send_tables(peer.role);

        quote! {
            #docs
            #[derive(Debug, Clone, Copy)]
            pub struct #ident;

            impl #duplex_peer for #ident {
                type Protocol = #protocol_ident;
                type Remote = #remote_ident;
                type Side = #side;
                const SEND_REQUIREMENTS: &'static [&'static #duplex_message_requirement_table] = &[#(#sends),*];
                const TIMEOUTS: &'static [#std_option<#std_duration>] = &[#(#timeouts),*];
            }
        }
    }

    fn generate_send_tables(&self, role: Role) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
        let [duplex_message, duplex_message_requirement_table, std_none] = self
            .type_mapper
            .rust()
            .runtime()
            .items([DUPLEX_MESSAGE, DUPLEX_MESSAGE_REQUIREMENT_TABLE, STD_NONE]);
        let outbound_messages: Vec<_> = self
            .plan
            .plan
            .messages
            .iter()
            .filter(|message| message.sender.role == role)
            .collect();
        let count = outbound_messages
            .iter()
            .map(|message| message.id + 1)
            .max()
            .unwrap_or(0);

        (0..count)
            .map(
                |id| match outbound_messages.iter().find(|message| message.id == id) {
                    Some(message) => {
                        let body = Self::generate_body(message, &quote!('static));

                        (
                            quote!(<#body as #duplex_message>::REQUIREMENTS),
                            quote!(<#body as #duplex_message>::TIMEOUT),
                        )
                    }
                    None => (
                        quote!(&#duplex_message_requirement_table::NONE),
                        quote!(#std_none),
                    ),
                },
            )
            .unzip()
    }
}
