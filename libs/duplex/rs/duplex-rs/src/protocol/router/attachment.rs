use duplex_protocol::{MessagePlan, Role, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::TYPECAST_CODEC;
use typedef_rs::runtime::STD_RC;
use typedef_rs::{RuntimeItem, RustIdent};

use crate::names::SymbolIdent;
use crate::protocol::ProtocolBuilder;
use crate::runtime::{
    CLIENT_BUILDER, DUPLEX_DISPATCH, DUPLEX_DRIVER, DUPLEX_INBOUND_MESSAGE,
    DUPLEX_INBOUND_NOTIFICATION, DUPLEX_MESSAGE, DUPLEX_NEXT_MESSAGE, DUPLEX_NEXT_NOTIFICATION,
    DUPLEX_PENDING_CONNECTION, DUPLEX_PROTOCOL, PROVIDER_BUILDER,
};

impl<'a> ProtocolBuilder<'a> {
    pub(super) fn role_builder(&self) -> RuntimeItem {
        match self.plan.role {
            Role::Client => CLIENT_BUILDER,
            Role::Provider => PROVIDER_BUILDER,
        }
    }

    pub(in crate::protocol) fn generate_router(&self) -> TokenStream2 {
        let [
            duplex_next_message,
            duplex_next_notification,
            std_rc,
            duplex_message,
            duplex_inbound_message,
            duplex_inbound_notification,
            duplex_protocol,
            duplex_pending_connection,
            duplex_driver,
            typecast_codec,
            builder,
            duplex_dispatch,
        ] = self.type_mapper.rust().runtime().items([
            DUPLEX_NEXT_MESSAGE,
            DUPLEX_NEXT_NOTIFICATION,
            STD_RC,
            DUPLEX_MESSAGE,
            DUPLEX_INBOUND_MESSAGE,
            DUPLEX_INBOUND_NOTIFICATION,
            DUPLEX_PROTOCOL,
            DUPLEX_PENDING_CONNECTION,
            DUPLEX_DRIVER,
            TYPECAST_CODEC,
            self.role_builder(),
            DUPLEX_DISPATCH,
        ]);
        let local_peer = self.plan.local_peer();
        let peer = local_peer.name.to_pascal_ident();
        let router = Symbol::Router(local_peer).to_pascal_ident();
        let inbound_messages: Vec<&MessagePlan<'_>> =
            self.plan.collect_inbound_messages().collect();
        let methods = inbound_messages.iter().map(|message| {
            self.generate_handler(message, duplex_next_message, duplex_next_notification)
        });
        let routes = inbound_messages
            .iter()
            .map(|message| Self::generate_route(message, std_rc));
        let dispatch_routes = inbound_messages
            .iter()
            .map(|message| Self::generate_dispatch_route(message, std_rc));
        let protocol = self.plan.protocol().name.to_pascal_ident();
        let bounds: Vec<TokenStream2> = inbound_messages
            .iter()
            .map(|message| {
                let body = Self::generate_body(message, &quote!('static));
                let sender = message.sender.name.to_pascal_ident();
                let exchange = self.generate_exchange(message);

                if message.has_response() {
                    quote! {
                        #body: #duplex_message<Sender = #sender, Exchange = #exchange>
                            + #duplex_inbound_message<C>,
                    }
                } else {
                    quote! {
                        #body: #duplex_message<Sender = #sender, Exchange = #exchange>
                            + #duplex_inbound_notification<C>,
                    }
                }
            })
            .collect();
        let has_connect_handler =
            self.plan.role == Role::Provider && self.plan.protocol().handshake.is_declared();
        let (open_method, open_route) = if has_connect_handler {
            (
                Some(quote! {
                    fn handle_connect(
                        &self,
                        open_payload: <#protocol as #duplex_protocol>::Open,
                        connection: #duplex_pending_connection<#protocol>,
                    );
                }),
                Some(quote! {
                    {
                        let router = #std_rc::clone(&router);
                        channel.handle_connect(move |open_payload, connection| {
                            router.handle_connect(open_payload, connection);
                        });
                    }
                }),
            )
        } else {
            (None, None)
        };
        let router_trait = (!inbound_messages.is_empty() || has_connect_handler).then(|| {
            quote! {
                pub trait #router: 'static {
                    #open_method
                    #(#methods)*

                    fn attach<D: #duplex_driver, C: #typecast_codec>(
                        self,
                        channel: &mut #builder<#peer, D, C>,
                    )
                    where
                        Self: Sized,
                            #(#bounds)*
                    {
                        let router = #std_rc::new(self);
                        #open_route
                        #(#routes)*
                    }
                }
            }
        });
        let attach_dispatch = (!inbound_messages.is_empty()).then(|| {
            quote! {
                impl #peer {
                    pub fn attach_dispatch<D: #duplex_driver, T: #duplex_dispatch, C: #typecast_codec>(
                        channel: &mut #builder<#peer, D, C>,
                        dispatch: &#std_rc<T>,
                    )
                    where
                        #(#bounds)*
                    {
                        #(#dispatch_routes)*
                    }
                }
            }
        });

        quote! {
            #router_trait
            #attach_dispatch
        }
    }
}
