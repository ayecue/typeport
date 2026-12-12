mod channel;
mod declaration;
mod message;
mod message_field_type_mapper;
mod peer;
mod router;

use duplex_protocol::{Role, RolePlan, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout_rs::{BinaryTypeMapper, RefIdent};
use typedef_rs::RustIdent;

use crate::names::SymbolIdent;

pub struct ProtocolBuilder<'a> {
    plan: RolePlan<'a, 'a>,
    type_mapper: &'a BinaryTypeMapper<'a>,
}

impl<'a> ProtocolBuilder<'a> {
    pub fn new(plan: RolePlan<'a, 'a>, type_mapper: &'a BinaryTypeMapper<'a>) -> Self {
        Self { plan, type_mapper }
    }

    /// Excludes schema declarations.
    pub fn list_declared_names(&self) -> Vec<String> {
        let protocol = self.plan.protocol();
        let local_peer = self.plan.local_peer();
        let peers = Role::ALL.map(|role| protocol.find_peer(role));
        let message_idents = self.plan.plan.messages.iter().flat_map(|message| {
            [
                message.message.name.to_pascal_ident(),
                message.message.name.to_ref_ident(),
            ]
        });
        let peer_idents = peers.into_iter().flat_map(|peer| {
            [
                peer.name.to_pascal_ident(),
                Symbol::Channel(peer).to_pascal_ident(),
            ]
        });

        [
            protocol.name.to_pascal_ident(),
            Symbol::Router(local_peer).to_pascal_ident(),
            Symbol::Notification(local_peer).to_pascal_ident(),
        ]
        .into_iter()
        .chain(message_idents)
        .chain(peer_idents)
        .map(|ident| ident.to_string())
        .chain(["attach_dispatch".to_owned()])
        .collect()
    }

    pub fn generate(&self) -> TokenStream2 {
        let protocol = self.generate_protocol();
        let peers = Role::ALL.map(|role| self.generate_peer(role));
        let messages = self
            .plan
            .plan
            .messages
            .iter()
            .map(|message| self.generate_message(message));
        let router = self.generate_router();
        let channels = Role::ALL.map(|role| self.generate_channel(role));
        let notifications = self.generate_notifications();

        quote! {
            #protocol
            #(#peers)*
            #(#messages)*
            #router
            #(#channels)*
            #notifications
        }
    }
}
