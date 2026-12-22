use duplex_protocol::{MessagePlan, Role, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::TYPECAST_CODEC;
use typedef_rs::runtime::{
    STD_CLONE, STD_FN, STD_OPTION, STD_RC, TYPEDEF_FIELD_ACCESS, TYPEDEF_FIELD_METADATA,
    TYPEDEF_METADATA, TYPEDEF_TAG, TYPEDEF_VALUE_REF,
};
use typedef_rs::{RustDocumentation, RustIdent};

use super::ProtocolBuilder;
use crate::names::SymbolIdent;
use crate::runtime::{
    DUPLEX_CHANNEL, DUPLEX_DISPATCH, DUPLEX_DRIVER, DUPLEX_INBOUND_MESSAGE,
    DUPLEX_INBOUND_NOTIFICATION, DUPLEX_MESSAGE, DUPLEX_NEXT_MESSAGE, DUPLEX_NEXT_NOTIFICATION,
    DUPLEX_PENDING_CONNECTION, DUPLEX_PROTOCOL,
};

impl<'a> ProtocolBuilder<'a> {
    pub(super) fn generate_router(&self) -> TokenStream2 {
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
            duplex_channel,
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
            DUPLEX_CHANNEL,
            DUPLEX_DISPATCH,
        ]);
        let local_peer = self.plan.local_peer();
        let peer = local_peer.name.to_pascal_ident();
        let router = Symbol::Router(local_peer).to_pascal_ident();
        let inbound_messages: Vec<&MessagePlan<'_>> =
            self.plan.collect_inbound_messages().collect();
        let methods = inbound_messages.iter().map(|message| {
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
                let reference = self.generate_notification_ref(message, &quote!('_));

                quote! {
                    fn #method(&self, message: #reference, next: #duplex_next_notification<#body>) {
                        next.call(message);
                    }
                }
            }
        });
        let routes = inbound_messages.iter().map(|message| {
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
        });
        let dispatch_routes = inbound_messages.iter().map(|message| {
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
        });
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
                        channel: &#duplex_channel<#peer, D, C>,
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
                pub fn attach_dispatch<D: #duplex_driver, T: #duplex_dispatch, C: #typecast_codec>(
                    channel: &#duplex_channel<#peer, D, C>,
                    dispatch: &#std_rc<T>,
                )
                where
                    #(#bounds)*
                {
                    #(#dispatch_routes)*
                }
            }
        });

        quote! {
            #router_trait
            #attach_dispatch
        }
    }

    pub(super) fn generate_notifications(&self) -> Option<TokenStream2> {
        let [
            duplex_inbound_notification,
            typedef_metadata,
            typedef_field_access,
            duplex_driver,
            typecast_codec,
            duplex_channel,
            std_fn,
            std_clone,
            typedef_tag,
            typedef_field_metadata,
            std_option,
            typedef_value_ref,
        ] = self.type_mapper.rust().runtime().items([
            DUPLEX_INBOUND_NOTIFICATION,
            TYPEDEF_METADATA,
            TYPEDEF_FIELD_ACCESS,
            DUPLEX_DRIVER,
            TYPECAST_CODEC,
            DUPLEX_CHANNEL,
            STD_FN,
            STD_CLONE,
            TYPEDEF_TAG,
            TYPEDEF_FIELD_METADATA,
            STD_OPTION,
            TYPEDEF_VALUE_REF,
        ]);
        let local_peer = self.plan.local_peer();
        let notifications: Vec<&MessagePlan<'_>> = self
            .plan
            .collect_inbound_messages()
            .filter(|message| Self::is_notification(message))
            .collect();

        if notifications.is_empty() {
            return None;
        }

        let peer = local_peer.name.to_pascal_ident();
        let ident = Symbol::Notification(local_peer).to_pascal_ident();
        let variants: Vec<_> = notifications
            .iter()
            .map(|message| message.message.name.to_pascal_ident())
            .collect();
        let bodies: Vec<_> = notifications
            .iter()
            .map(|message| Self::generate_body(message, &quote!('static)))
            .collect();
        let names = notifications.iter().map(|message| &message.message.name);
        let members =
            notifications
                .iter()
                .zip(&variants)
                .zip(&bodies)
                .map(|((message, variant), body)| {
                    let docs = message.message.docs.to_doc_attributes();

                    quote! { #docs #variant(#body) }
                });
        let attachments =
            notifications
                .iter()
                .zip(&variants)
                .zip(&bodies)
                .map(|((message, variant), body)| {

                    let message_value = if self.has_reference(message) {
                        quote!(message.into_owned())
                    } else {
                        quote!(message)
                    };

                    quote! {
                        {
                            let deliver = deliver.clone();
                            channel.subscribe::<#body>(move |message, _| deliver(Self::#variant(#message_value)));
                        }
                    }
                });

        let notification_bounds = bodies
            .iter()
            .map(|body| quote!(#body: #duplex_inbound_notification<C>,));
        let tags = variants.iter().zip(&bodies).map(
            |(variant, body)| quote!(Self::#variant(_) => <#body as #typedef_metadata>::TAGS,),
        );
        let fields = variants.iter().map(
            |variant| quote!(Self::#variant(message) => #typedef_field_access::fields(message),),
        );
        let field_lookups = variants.iter().map(|variant| {
            quote!(Self::#variant(message) => #typedef_field_access::find_field(message, name),)
        });

        Some(quote! {
            #[derive(Debug, Clone, PartialEq)]
            pub enum #ident {
                #(#members,)*
            }

            impl #ident {
                pub fn attach<D: #duplex_driver, C: #typecast_codec>(
                    channel: &#duplex_channel<#peer, D, C>,
                    deliver: impl #std_fn(Self) + #std_clone + 'static,
                )
                where
                        #(#notification_bounds)*
                {
                    #(#attachments)*
                }

                #[must_use]
                pub fn name(&self) -> &'static str {
                    match self {
                        #(Self::#variants(_) => #names,)*
                    }
                }

                #[must_use]
                pub fn tags(&self) -> &'static [#typedef_tag] {
                    match self {
                        #(#tags)*
                    }
                }
            }

            impl #typedef_field_access for #ident {
                fn fields(&self) -> &'static [#typedef_field_metadata] {
                    match self {
                        #(#fields)*
                    }
                }

                fn find_field(&self, name: &str) -> #std_option<#typedef_value_ref<'_>> {
                    match self {
                        #(#field_lookups)*
                    }
                }
            }
        })
    }
}
