use duplex_protocol::{MessagePlan, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::RuntimeRef;

use crate::names::SymbolIdent;
use crate::protocol::ProtocolBuilder;

impl<'a> ProtocolBuilder<'a> {
    pub(super) fn generate_handler(
        &self,
        message: &MessagePlan<'_>,
        duplex_next_message: RuntimeRef<'_>,
        duplex_next_notification: RuntimeRef<'_>,
    ) -> TokenStream2 {
        let method = Symbol::Handler(message.message).to_snake_ident();
        let body = Self::generate_body(message, &quote!('static));

        if message.has_response() {
            let responder = self.generate_responder(message);

            quote! {
                fn #method(
                    &self,
                    message: #body,
                    responder: #responder,
                    next: #duplex_next_message<#body>,
                ) {
                    next.call(message, responder);
                }
            }
        } else {
            let reference = self.message_ref_type(message, &quote!('_));

            quote! {
                fn #method(&self, message: #reference, next: #duplex_next_notification<#body>) {
                    next.call(message);
                }
            }
        }
    }

    pub(super) fn generate_route(
        message: &MessagePlan<'_>,
        std_rc: RuntimeRef<'_>,
    ) -> TokenStream2 {
        let method = Symbol::Handler(message.message).to_snake_ident();
        let body = Self::generate_body(message, &quote!('static));

        if message.has_response() {
            quote! {
                {
                    let router = #std_rc::clone(&router);
                    channel.handle(move |message: #body, responder, next| {
                        router.#method(message, responder, next);
                    });
                }
            }
        } else {
            quote! {
                {
                    let router = #std_rc::clone(&router);
                    channel.subscribe::<#body>(move |message, next| router.#method(message, next));
                }
            }
        }
    }

    pub(super) fn generate_dispatch_route(
        message: &MessagePlan<'_>,
        std_rc: RuntimeRef<'_>,
    ) -> TokenStream2 {
        let body = Self::generate_body(message, &quote!('static));

        if message.has_response() {
            quote! {
                {
                    let dispatch = #std_rc::clone(dispatch);
                    channel.handle(move |message: #body, responder, next| {
                        #std_rc::clone(&dispatch).dispatch_message(message, responder, next);
                    });
                }
            }
        } else {
            quote! {
                {
                    let dispatch = #std_rc::clone(dispatch);
                    channel.subscribe::<#body>(move |message, next| {
                        dispatch.dispatch_notification::<#body>(message, next);
                    });
                }
            }
        }
    }
}
