use duplex_protocol::Role;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::runtime::{STD_NONE, STD_OPTION};
use typedef_rs::{RuntimeRef, ToLiteral};

use super::MigrationBuilder;
use crate::runtime::DUPLEX_ROLE;

impl<'a> MigrationBuilder<'a> {
    pub(super) fn generate_older_messages(&self, std_some: RuntimeRef<'_>) -> Vec<TokenStream2> {
        let mut older_ids: Vec<((u32, u32), Vec<TokenStream2>)> = Vec::new();

        for migration in &self.plan.messages {
            let role = self.generate_role(migration.older_message.message.receiver);
            let ids = (migration.newer_message.id, migration.older_message.id);

            match older_ids
                .iter_mut()
                .find(|(candidate, _)| *candidate == ids)
            {
                Some((_, roles)) => roles.push(role),
                None => older_ids.push((ids, vec![role])),
            }
        }

        older_ids
            .into_iter()
            .map(|((newer_id, older_id), roles)| {
                let (newer_id, older_id) = (newer_id.to_literal(), older_id.to_literal());

                quote! { (#(#roles)|*, #newer_id) => #std_some(#older_id), }
            })
            .collect()
    }

    pub(super) fn generate_find_older_message(&self, cases: &[TokenStream2]) -> TokenStream2 {
        let [duplex_role, std_option, std_none] =
            self.runtime().items([DUPLEX_ROLE, STD_OPTION, STD_NONE]);

        if cases.is_empty() {
            return quote! {
                fn find_older_message(&self, _: #duplex_role, _: u32) -> #std_option<u32> {
                    #std_none
                }
            };
        }

        quote! {
            fn find_older_message(&self, receiver: #duplex_role, type_id: u32) -> #std_option<u32> {
                match (receiver, type_id) {
                    #(#cases)*
                    _ => #std_none,
                }
            }
        }
    }

    pub(super) fn generate_role(&self, role: Role) -> TokenStream2 {
        let duplex_role = self.runtime().item(DUPLEX_ROLE);

        match role {
            Role::Client => quote!(#duplex_role::Client),
            Role::Provider => quote!(#duplex_role::Provider),
        }
    }
}
