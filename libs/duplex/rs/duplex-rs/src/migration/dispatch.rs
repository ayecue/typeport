use duplex_protocol::{MessageMigration, MessageSegment};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use typecast_rs::runtime::TYPECAST_CODEC;
use typedef_rs::ToLiteral;
use typedef_rs::runtime::{STD_ERR, STD_OK, STD_RESULT};
use typedef_schema::Direction;

use super::MigrationBuilder;
use crate::runtime::{DUPLEX_ERROR_CODE, DUPLEX_MESSAGE_SEGMENT, DUPLEX_ROLE};

impl<'a> MigrationBuilder<'a> {
    pub(super) fn generate_migrate(
        &self,
        has_rewrites: bool,
        cases: &[TokenStream2],
    ) -> TokenStream2 {
        let [
            std_err,
            duplex_error_code,
            duplex_message_segment,
            duplex_role,
            typecast_codec,
            std_result,
        ] = self.runtime().items([
            STD_ERR,
            DUPLEX_ERROR_CODE,
            DUPLEX_MESSAGE_SEGMENT,
            DUPLEX_ROLE,
            TYPECAST_CODEC,
            STD_RESULT,
        ]);
        let version_error = quote!(#std_err(#duplex_error_code::UnsupportedVersion));
        let (reader, writer) = if has_rewrites {
            (quote!(reader), quote!(writer))
        } else {
            (quote!(_), quote!(_))
        };
        let (segment, receiver, type_id, body) = if cases.is_empty() {
            (quote!(_), quote!(_), quote!(_), version_error)
        } else {
            (
                quote!(segment),
                quote!(receiver),
                quote!(type_id),
                quote! {
                    match (receiver, segment, type_id) {
                        #(#cases)*
                        _ => #version_error,
                    }
                },
            )
        };

        quote! {
            fn migrate(
                &self,
                #segment: #duplex_message_segment,
                #receiver: #duplex_role,
                #type_id: u32,
                #reader: &mut <C as #typecast_codec>::Reader<'_>,
                #writer: &mut <C as #typecast_codec>::Writer,
            ) -> #std_result<u32, #duplex_error_code> {
                #body
            }
        }
    }

    pub(super) fn generate_passthrough_cases(&self) -> Vec<TokenStream2> {
        let std_ok = self.runtime().item(STD_OK);

        self.plan
            .messages
            .iter()
            .flat_map(|migration| {
                let role = self.generate_role(migration.older_message.message.receiver);

                migration.passthrough_segments.iter().map(move |&segment| {
                    let is_up = Self::is_upcast(migration, segment);
                    let (from_id, to_id) = if is_up {
                        (migration.older_message.id, migration.newer_message.id)
                    } else {
                        (migration.newer_message.id, migration.older_message.id)
                    };
                    let (from_id, to_id) = (from_id.to_literal(), to_id.to_literal());
                    let segment = self.generate_segment(segment);

                    quote! {
                        (#role, #segment, #from_id) => #std_ok(#to_id),
                    }
                })
            })
            .collect()
    }

    fn is_upcast(migration: &MessageMigration<'_, '_>, segment: MessageSegment) -> bool {
        let is_up = migration.message.direction == Direction::Up;

        is_up != segment.is_response()
    }

    pub(super) fn generate_segment(&self, segment: MessageSegment) -> TokenStream2 {
        let duplex_message_segment = self.runtime().item(DUPLEX_MESSAGE_SEGMENT);
        let variant = format_ident!("{}", segment.to_pascal());

        quote!(#duplex_message_segment::#variant)
    }
}
