use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::Ident;
use typedef_rs::runtime::{STD_OPTION, STD_SOME};

use crate::protocol::ProtocolBuilder;
use crate::runtime::{DECLARED_HANDSHAKE, PROVIDER_PROTOCOL};

impl<'a> ProtocolBuilder<'a> {
    pub(super) fn generate_provider_protocol(
        &self,
        ident: &Ident,
        has_handshake: bool,
    ) -> TokenStream2 {
        let runtime = self.type_mapper.rust().runtime();
        let provider = runtime.item(PROVIDER_PROTOCOL);

        if has_handshake {
            let marker = runtime.item(DECLARED_HANDSHAKE);

            quote! {
                impl #provider for #ident {}
                impl #marker for #ident {}
            }
        } else {
            let option = runtime.item(STD_OPTION);
            let some = runtime.item(STD_SOME);

            quote! {
                impl #provider for #ident {
                    const AUTOMATIC_ACK: #option<Self::Ack> = #some(());
                }
            }
        }
    }
}
