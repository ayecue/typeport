use duplex_protocol::{Role, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::TYPECAST_CODEC;
use typedef_rs::RustIdent;
use typedef_rs::runtime::STD_RESULT;

use super::ProtocolBuilder;
use crate::names::SymbolIdent;
use crate::runtime::{
    CLIENT_CHANNEL, DUPLEX_DRIVER, DUPLEX_ERROR, DUPLEX_EXCHANGE, DUPLEX_MESSAGE,
    DUPLEX_OUTBOUND_MESSAGE, PROVIDER_CHANNEL,
};

impl<'a> ProtocolBuilder<'a> {
    pub(super) fn generate_channel(&self) -> TokenStream2 {
        let [
            std_result,
            duplex_message,
            duplex_exchange,
            duplex_error,
            duplex_outbound_message,
            duplex_driver,
            typecast_codec,
            duplex_channel,
        ] = self.type_mapper.rust().runtime().items([
            STD_RESULT,
            DUPLEX_MESSAGE,
            DUPLEX_EXCHANGE,
            DUPLEX_ERROR,
            DUPLEX_OUTBOUND_MESSAGE,
            DUPLEX_DRIVER,
            TYPECAST_CODEC,
            match self.plan.role {
                Role::Client => CLIENT_CHANNEL,
                Role::Provider => PROVIDER_CHANNEL,
            },
        ]);
        let local_peer = self.plan.local_peer();
        let peer = local_peer.name.to_pascal_ident();
        let channel = Symbol::Channel(local_peer).to_pascal_ident();
        let messages: Vec<_> = self
            .plan
            .plan
            .collect_inbound_messages(self.plan.role.remote_role())
            .map(|message| {
                let method = Symbol::SendMethod(message.message).to_snake_ident();
                let body = Self::generate_body(message, &quote!('_));
                let static_body = Self::generate_body(message, &quote!('static));
                let handle = quote! {
                    #std_result<
                        <<#static_body as #duplex_message>::Exchange as #duplex_exchange>::Handle,
                        #duplex_error,
                    >
                };

                (method, body, handle)
            })
            .collect();
        let bounds = self
            .plan
            .plan
            .collect_inbound_messages(self.plan.role.remote_role())
            .map(|message| {
                let body = Self::generate_body(message, &quote!('a));
                let sender = message.sender.name.to_pascal_ident();
                let exchange = self.generate_exchange(message);

                quote! {
                    for<'a> #body: #duplex_message<Sender = #sender, Exchange = #exchange>
                        + #duplex_outbound_message<C>,
                }
            });
        let declarations = messages.iter().map(|(method, body, handle)| {
            quote! {
                /// # Errors
                ///
                /// Fails when the channel doesn't take the message: it is closed or at a limit, or the message
                /// doesn't encode.
                fn #method(&self, message: &#body) -> #handle;
            }
        });
        let implementations = messages.iter().map(|(method, body, handle)| {
            quote! {
                fn #method(&self, message: &#body) -> #handle {
                    self.send(message)
                }
            }
        });

        quote! {
            #[allow(
                clippy::trivially_copy_pass_by_ref,
                reason = "every message is sent by reference, whatever its size"
            )]
            pub trait #channel {
                #(#declarations)*
            }

            impl<D: #duplex_driver, C: #typecast_codec> #channel for #duplex_channel<#peer, D, C>
            where
                #(#bounds)*
            {
                #(#implementations)*
            }
        }
    }
}
