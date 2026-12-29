use duplex_protocol::{MessagePlan, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::TYPECAST_CODEC;
use typedef_rs::runtime::{
    STD_CLONE, STD_FN, STD_OPTION, TYPEDEF_FIELD_ACCESS, TYPEDEF_FIELD_METADATA, TYPEDEF_METADATA,
    TYPEDEF_TAG, TYPEDEF_VALUE_REF,
};
use typedef_rs::{RustDocumentation, RustIdent};

use crate::names::SymbolIdent;
use crate::protocol::ProtocolBuilder;
use crate::runtime::{DUPLEX_DRIVER, DUPLEX_INBOUND_NOTIFICATION};

impl<'a> ProtocolBuilder<'a> {
    pub(in crate::protocol) fn generate_notifications(&self) -> Option<TokenStream2> {
        let [
            duplex_inbound_notification,
            typedef_metadata,
            typedef_field_access,
            duplex_driver,
            typecast_codec,
            builder,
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
            self.role_builder(),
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
                    channel: &mut #builder<#peer, D, C>,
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
