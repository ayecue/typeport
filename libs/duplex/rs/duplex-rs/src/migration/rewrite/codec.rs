use duplex_protocol::Symbol;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_rs::runtime::{TYPECAST_DECODE, TYPECAST_ENCODE};
use typedef_rs::ToLiteral;
use typedef_rs::runtime::STD_OK;

use super::segment::SegmentRewrite;
use crate::migration::MigrationBuilder;
use crate::names::SymbolIdent;
use crate::runtime::{DUPLEX_ERROR_CODE, DUPLEX_MIGRATION_FAILURE};

impl<'a> MigrationBuilder<'a> {
    pub(in crate::migration) fn generate_rewrite_case(
        &self,
        segment_rewrite: &SegmentRewrite<'_, '_>,
    ) -> TokenStream2 {
        let [typecast_decode, duplex_error_code, typecast_encode, std_ok] =
            self.runtime()
                .items([TYPECAST_DECODE, DUPLEX_ERROR_CODE, TYPECAST_ENCODE, STD_OK]);
        let failure = self.runtime().item(DUPLEX_MIGRATION_FAILURE);
        let migration = segment_rewrite.migration;
        let role = self.generate_role(migration.older_message.message.receiver);
        let segment = self.generate_segment(segment_rewrite.segment);
        let (from_id, to_id) = if segment_rewrite.direction.is_from_newer() {
            (migration.newer_message.id, migration.older_message.id)
        } else {
            (migration.older_message.id, migration.newer_message.id)
        };
        let (from_id, to_id) = (from_id.to_literal(), to_id.to_literal());
        let (from_type, _) = self.generate_types(segment_rewrite);
        let mut read = quote!(#typecast_decode::<C>::decode(reader));
        let mut write = quote!(#typecast_encode::<C>::encode(&value, writer));

        if let Some(rewrite) = segment_rewrite.rewrite {
            let types = &self
                .select_side(segment_rewrite.direction.is_from_newer())
                .types;

            if let Some(layout) = types.string_layout(rewrite.from) {
                read = quote!(C::read_with_layout(reader, #layout, #typecast_decode::<C>::decode));
            }

            if let Some(layout) = types.string_layout(rewrite.to) {
                write = quote!(C::write_with_layout(writer, #layout, |writer| #write));
            }
        }

        let method =
            Symbol::MigrateMethod(migration.newer_message.message, segment_rewrite.segment)
                .to_snake_ident();

        quote! {
            (#role, #segment, #from_id) => {
                let value: #from_type = #read
                    .map_err(|_| #duplex_error_code::MalformedMessage)?;
                let value = self.0.#method(value)?;
                #write.map_err(#failure::from_codec)?;
                #std_ok(#to_id)
            }
        }
    }
}
