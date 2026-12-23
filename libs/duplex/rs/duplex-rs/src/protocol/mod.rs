mod channel;
mod declaration;
mod message;
mod message_field_type_mapper;
mod peer;
mod router;

use std::collections::{BTreeMap, BTreeSet};

use duplex_protocol::{Role, RolePlan, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::Ident;
use typecast_binary_layout_rs::{BinaryTypeMapper, RefIdent};
use typedef_rs::RustIdent;

use crate::names::SymbolIdent;

pub struct ProtocolBuilder<'a> {
    plan: RolePlan<'a, 'a>,
    type_mapper: &'a BinaryTypeMapper<'a>,
    reference_names: BTreeMap<&'a str, Ident>,
}

impl<'a> ProtocolBuilder<'a> {
    pub fn new(
        plan: RolePlan<'a, 'a>,
        type_mapper: &'a BinaryTypeMapper<'a>,
        schema_names: Vec<String>,
    ) -> Self {
        let protocol = plan.protocol();
        let local_peer = plan.local_peer();
        let peers = Role::ALL.map(|role| protocol.find_peer(role));
        let message_idents = plan
            .plan
            .messages
            .iter()
            .map(|message| message.message.name.to_pascal_ident());
        let peer_idents = peers.into_iter().map(|peer| peer.name.to_pascal_ident());

        let mut names: BTreeSet<_> = [
            protocol.name.to_pascal_ident(),
            Symbol::Router(local_peer).to_pascal_ident(),
            Symbol::Channel(local_peer).to_pascal_ident(),
            Symbol::Notification(local_peer).to_pascal_ident(),
        ]
        .into_iter()
        .chain(message_idents)
        .chain(peer_idents)
        .map(|ident| ident.to_string())
        .chain(["attach_dispatch".to_owned()])
        .chain(schema_names)
        .collect();

        // A declared `LookupRef` takes precedence over the view of `Lookup`.
        let mut reference_names = BTreeMap::new();
        for message in &plan.plan.messages {
            if !(Self::is_notification(message)
                || message.has_response() && message.message.receiver == plan.role)
                || type_mapper.is_plain_body(&message.body)
            {
                continue;
            }
            let name = message.message.name.as_str();
            let base = name.to_ref_ident();
            let mut ident = base.clone();
            let mut suffix = 2;
            while !names.insert(ident.to_string()) {
                ident = format_ident!("{base}{suffix}");
                suffix += 1;
            }
            reference_names.insert(name, ident);
        }
        type_mapper.rust().runtime().declare_names(names);
        Self {
            plan,
            type_mapper,
            reference_names,
        }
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
        let channel = self.generate_channel();
        let notifications = self.generate_notifications();

        quote! {
            #protocol
            #(#peers)*
            #(#messages)*
            #router
            #channel
            #notifications
        }
    }

    pub fn has_borrowed_requests(&self) -> bool {
        self.plan
            .collect_inbound_messages()
            .any(|message| message.has_response() && self.has_reference(message))
    }
}
