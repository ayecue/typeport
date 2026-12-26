use duplex_protocol::{MigrationPlan, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::runtime::{STD_OK, STD_RESULT};
use typedef_rs::{RustIdent, RustMigrationBuilder};
use typedef_schema::TypeShape;

use super::segment::SegmentRewrite;
use crate::migration::MigrationBuilder;
use crate::names::SymbolIdent;
use crate::runtime::{DUPLEX_ERROR_CODE, DUPLEX_MIGRATION_FAILURE};

impl<'a> MigrationBuilder<'a> {
    pub(in crate::migration) fn generate_method(
        &self,
        segment_rewrite: &SegmentRewrite<'_, '_>,
        conversions: &RustMigrationBuilder<'_>,
    ) -> TokenStream2 {
        let [std_ok, std_result, duplex_error_code] =
            self.runtime()
                .items([STD_OK, STD_RESULT, DUPLEX_ERROR_CODE]);
        let failure = self.runtime().item(DUPLEX_MIGRATION_FAILURE);
        let migration = segment_rewrite.migration;
        let method =
            Symbol::MigrateMethod(migration.newer_message.message, segment_rewrite.segment)
                .to_snake_ident();
        let (from_type, to_type) = self.generate_types(segment_rewrite);
        let (body, parameter) = match segment_rewrite.rewrite {
            None => {
                let message_rewrite = migration.message;
                let body = message_rewrite.automatic.then(|| {
                    let fields = conversions.convert_fields(
                        message_rewrite.direction,
                        &MigrationPlan::collect_fields(message_rewrite.from),
                        (
                            &MigrationPlan::to_path(message_rewrite.to),
                            &MigrationPlan::collect_fields(message_rewrite.to),
                        ),
                        &|field| quote!(message.#field),
                        true,
                    );
                    let to_path = self
                        .select_side(!message_rewrite.direction.is_from_newer())
                        .path;
                    let ident = message_rewrite.to.message.name.to_pascal_ident();

                    quote! {{
                        #failure::convert(|| #std_ok(#to_path::#ident { #fields }))
                    }}
                });
                let parameter = if body.is_some() && message_rewrite.from.body.is_empty() {
                    quote!(_message)
                } else {
                    quote!(message)
                };

                (body, parameter)
            }
            Some(migrate) => {
                let body = migrate.automatic.then(|| {
                    if matches!(
                        migrate.from,
                        TypeShape::Bool
                            | TypeShape::Char
                            | TypeShape::Number(..)
                            | TypeShape::String(..)
                            | TypeShape::Bytes(_)
                    ) {
                        return quote! {{ #std_ok(value) }};
                    }

                    let value = conversions.convert(
                        migrate.direction,
                        migrate.from,
                        migrate.to,
                        &quote!(value),
                        false,
                    );

                    quote! {{
                        #failure::convert(|| {
                            let converted = #value;
                            #std_ok(converted)
                        })
                    }}
                });

                (body, quote!(value))
            }
        };
        let terminator = body.is_none().then(|| quote!(;));

        quote! {
            /// # Errors
            ///
            /// Fails with the error code that the message fails as when it doesn't migrate.
            fn #method(&self, #parameter: #from_type) -> #std_result<#to_type, #duplex_error_code>
            #body
            #terminator
        }
    }
}
