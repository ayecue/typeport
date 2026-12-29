use duplex_protocol::{MigrationPlan, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::runtime::{STD_OK, STD_RESULT};
use typedef_rs::{RustIdent, RustMigrationBuilder};

use super::segment::SegmentRewrite;
use crate::migration::MigrationBuilder;
use crate::names::SymbolIdent;
use crate::runtime::{DUPLEX_ERROR_CODE, DUPLEX_MIGRATION_FAILURE};

impl<'a> MigrationBuilder<'a> {
    pub(in crate::migration) fn generate_method<'d>(
        &self,
        segment_rewrite: &SegmentRewrite<'_, 'd>,
        conversions: &RustMigrationBuilder<'d>,
    ) -> Vec<TokenStream2> {
        let [std_ok, std_result, duplex_error_code] =
            self.runtime()
                .items([STD_OK, STD_RESULT, DUPLEX_ERROR_CODE]);
        let failure = self.runtime().item(DUPLEX_MIGRATION_FAILURE);
        let migration = segment_rewrite.migration;
        let method =
            Symbol::MigrateMethod(migration.newer_message.message, segment_rewrite.segment)
                .to_snake_ident();
        let (from_type, to_type) = self.generate_types(segment_rewrite);
        let mut extra_hooks = Vec::new();
        let (body, parameter) = match segment_rewrite.rewrite {
            None => {
                let message_rewrite = migration.message;
                let body = message_rewrite.automatic.then(|| {
                    let from_fields = MigrationPlan::collect_fields(message_rewrite.from);
                    let to_fields = MigrationPlan::collect_fields(message_rewrite.to);
                    let to_path_str = MigrationPlan::to_path(message_rewrite.to);
                    let manual_fields = conversions.collect_manual_fields(
                        message_rewrite.direction,
                        &to_path_str,
                        &to_fields,
                    );
                    let hook_prefix = migration.newer_message.message.name.as_str();
                    let target_types = conversions.resolve_target_types(message_rewrite.direction);
                    let hook_bindings: Vec<TokenStream2> = manual_fields
                        .iter()
                        .map(|field| {
                            let error = conversions.generate_error_type();
                            let ident = field.name.to_snake_ident();
                            let hook = RustMigrationBuilder::to_field_method_ident(
                                message_rewrite.direction,
                                hook_prefix,
                                &field.name,
                            );
                            let field_ty = target_types.map_field(field);

                            extra_hooks.push(quote! {
                                /// # Errors
                                ///
                                /// Fails when the field value cannot be migrated.
                                fn #hook(&self, message: &#from_type) -> #std_result<#field_ty, #error>;
                            });

                            quote!(let #ident = self.#hook(&message)?;)
                        })
                        .collect();
                    let fields = conversions.convert_fields(
                        message_rewrite.direction,
                        &from_fields,
                        (&to_path_str, &to_fields),
                        &|field| quote!(message.#field),
                        true,
                    );
                    let to_path = self
                        .select_side(!message_rewrite.direction.is_from_newer())
                        .path;
                    let ident = message_rewrite.to.message.name.to_pascal_ident();

                    if hook_bindings.is_empty() {
                        quote! {{
                            #failure::convert(|| #std_ok(#to_path::#ident { #fields }))
                        }}
                    } else {
                        quote! {{
                            #failure::convert(|| {
                                #(#hook_bindings)*
                                #std_ok(#to_path::#ident { #fields })
                            })
                        }}
                    }
                });
                let parameter = if body.is_some()
                    && message_rewrite.from.body.is_empty()
                    && extra_hooks.is_empty()
                {
                    quote!(_message)
                } else {
                    quote!(message)
                };

                (body, parameter)
            }
            Some(migrate) => {
                let body = migrate.automatic.then(|| {
                    if !RustMigrationBuilder::needs_conversion(migrate.from, migrate.to) {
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
                            let result = #value;
                            #std_ok(result)
                        })
                    }}
                });

                (body, quote!(value))
            }
        };
        let terminator = body.is_none().then(|| quote!(;));

        let mut methods = vec![quote! {
            /// # Errors
            ///
            /// Fails with the error code that the message fails as when it doesn't migrate.
            fn #method(&self, #parameter: #from_type) -> #std_result<#to_type, #duplex_error_code>
            #body
            #terminator
        }];

        methods.extend(extra_hooks);

        methods
    }
}
