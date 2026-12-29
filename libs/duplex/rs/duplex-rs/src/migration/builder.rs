use duplex_protocol::{HandshakePayloadMigration, MigrationPlan, Role, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::Ident;
use typecast_rs::runtime::{TYPECAST_CODEC, TYPECAST_DECODE, TYPECAST_ENCODE};
use typedef_rs::runtime::{STD_OK, STD_RESULT, STD_SOME, STD_VEC};
use typedef_rs::{ImportModuleTable, RuntimeImportTable, RustIdent, RustMigrationBuilder};

use super::Side;
use crate::runtime::{
    DUPLEX_DRIVER, DUPLEX_ERROR_CODE, DUPLEX_MIGRATION, DUPLEX_MIGRATION_FAILURE, DUPLEX_PEER,
    PROVIDER_BUILDER, PROVIDER_SIDE,
};

pub(crate) struct MigrationBuilder<'a> {
    pub(super) plan: MigrationPlan<'a, 'a>,
    pub(super) older_side: Side<'a>,
    pub(super) newer_side: Side<'a>,
    imports: Option<&'a ImportModuleTable>,
}

impl<'a> MigrationBuilder<'a> {
    pub fn new(plan: MigrationPlan<'a, 'a>, older_side: Side<'a>, newer_side: Side<'a>) -> Self {
        Self {
            plan,
            older_side,
            newer_side,
            imports: None,
        }
    }

    pub(super) fn runtime(&self) -> &'a RuntimeImportTable {
        self.newer_side.types.rust().runtime()
    }

    pub fn with_imports(mut self, imports: &'a ImportModuleTable) -> Self {
        self.imports = Some(imports);

        self
    }

    fn migration_idents(&self) -> (Ident, Ident) {
        let protocol = self.newer_side.protocol.protocol;
        let from_major = self.older_side.protocol.version.major;
        let name = Symbol::Migration(protocol, from_major).to_pascal();

        (name.to_ident(), format_ident!("{name}Rewrite"))
    }

    pub fn list_declared_names(&self) -> Vec<String> {
        let (trait_ident, rewrite_ident) = self.migration_idents();

        vec![trait_ident.to_string(), rewrite_ident.to_string()]
    }

    pub fn generate(&self) -> TokenStream2 {
        let [
            typecast_decode,
            typecast_encode,
            std_some,
            duplex_driver,
            typecast_codec,
            duplex_channel,
            duplex_peer,
            provider_side,
            duplex_migration,
        ] = self.runtime().items([
            TYPECAST_DECODE,
            TYPECAST_ENCODE,
            STD_SOME,
            DUPLEX_DRIVER,
            TYPECAST_CODEC,
            PROVIDER_BUILDER,
            DUPLEX_PEER,
            PROVIDER_SIDE,
            DUPLEX_MIGRATION,
        ]);
        let (trait_ident, rewrite_ident) = self.migration_idents();
        let conversions = RustMigrationBuilder::new(
            &self.plan.types,
            self.older_side.path,
            self.newer_side.path,
            self.runtime(),
        );
        let conversions = match self.imports {
            Some(imports) => conversions.with_imports(imports),
            None => conversions,
        };
        let segment_rewrites = self.collect_segment_rewrites();
        let mut methods: Vec<TokenStream2> = segment_rewrites
            .iter()
            .flat_map(|segment_rewrite| self.generate_method(segment_rewrite, &conversions))
            .collect();
        let (handshake_trait_methods, handshake_impl_methods, handshake_bounds) =
            self.generate_handshake_methods(&conversions);

        methods.extend(handshake_trait_methods);

        let type_methods = conversions.generate_methods(&self.plan.resolve_conversions());
        let migration_cases: Vec<TokenStream2> = segment_rewrites
            .iter()
            .map(|segment_rewrite| self.generate_rewrite_case(segment_rewrite))
            .chain(self.generate_passthrough_cases())
            .collect();
        let mut codec_bounds: Vec<TokenStream2> = segment_rewrites
            .iter()
            .map(|segment_rewrite| {
                let (from_type, to_type) = self.generate_types(segment_rewrite);

                quote! {
                    #from_type: #typecast_decode<C>,
                    #to_type: #typecast_encode<C>,
                }
            })
            .collect();

        codec_bounds.extend(handshake_bounds);

        let generate_provider = |side: &Side<'_>| side.generate_peer(Role::Provider);
        let (older_provider, newer_provider) = (
            generate_provider(&self.older_side),
            generate_provider(&self.newer_side),
        );
        let older_messages = self.generate_older_messages(std_some);
        let migrate = self.generate_migrate(!segment_rewrites.is_empty(), &migration_cases);
        let find_older_message = self.generate_find_older_message(&older_messages);

        quote! {
            pub trait #trait_ident: 'static {
                #(#methods)*

                #(#type_methods)*

                fn attach<P: #duplex_peer<Side = #provider_side>, D: #duplex_driver, C: #typecast_codec>(
                    self,
                    channel: &mut #duplex_channel<P, D, C>,
                )
                where
                    Self: Sized,
                    #(#codec_bounds)*
                {
                    channel.migrate(#rewrite_ident(self));
                }
            }

            struct #rewrite_ident<M>(M);

            impl<M: #trait_ident, C: #typecast_codec> #duplex_migration<C> for #rewrite_ident<M>
            where
                #(#codec_bounds)*
            {
                type Older = #older_provider;
                type Newer = #newer_provider;

                #migrate

                #find_older_message

                #(#handshake_impl_methods)*
            }
        }
    }

    fn generate_handshake_methods(
        &self,
        conversions: &RustMigrationBuilder<'_>,
    ) -> (Vec<TokenStream2>, Vec<TokenStream2>, Vec<TokenStream2>) {
        let mut trait_methods = Vec::new();
        let mut impl_methods = Vec::new();
        let mut bounds = Vec::new();

        for (method_name, payload) in [
            ("migrate_open", &self.plan.handshake.open),
            ("migrate_ack", &self.plan.handshake.ack),
            ("migrate_refusal", &self.plan.handshake.refusal),
        ] {
            if !payload.requires_migration() {
                continue;
            }

            let (trait_method, impl_method, method_bounds) =
                self.generate_handshake_payload_method(method_name, payload, conversions);

            trait_methods.push(trait_method);
            impl_methods.push(impl_method);
            bounds.extend(method_bounds);
        }

        (trait_methods, impl_methods, bounds)
    }

    fn generate_handshake_payload_method(
        &self,
        method_name: &str,
        payload: &HandshakePayloadMigration<'_, '_>,
        conversions: &RustMigrationBuilder<'_>,
    ) -> (TokenStream2, TokenStream2, Vec<TokenStream2>) {
        let [
            std_ok,
            std_result,
            std_vec,
            duplex_error_code,
            failure,
            typecast_decode,
            typecast_encode,
        ] = self.runtime().items([
            STD_OK,
            STD_RESULT,
            STD_VEC,
            DUPLEX_ERROR_CODE,
            DUPLEX_MIGRATION_FAILURE,
            TYPECAST_DECODE,
            TYPECAST_ENCODE,
        ]);
        let method_ident = format_ident!("{method_name}");
        let is_from_newer = payload.direction.is_from_newer();
        let (from_shape, to_shape) = if is_from_newer {
            (payload.newer, payload.older)
        } else {
            (payload.older, payload.newer)
        };
        let from_side = self.select_side(is_from_newer);
        let to_side = self.select_side(!is_from_newer);
        let from_ty = from_shape.map(|shape| from_side.types.rust().map_type(shape));
        let to_ty = to_shape.map(|shape| to_side.types.rust().map_type(shape));
        let mut bounds = Vec::new();

        if let Some(ty) = &from_ty {
            bounds.push(quote!(#ty: #typecast_decode<C>,));
        }

        if let Some(ty) = &to_ty {
            bounds.push(quote!(#ty: #typecast_encode<C>,));
        }

        let trait_method = match (from_shape, to_shape, &from_ty, &to_ty) {
            (Some(from_s), Some(to_s), Some(from_t), Some(to_t)) => {
                let body = payload.automatic.then(|| {
                    if !RustMigrationBuilder::needs_conversion(from_s, to_s) {
                        return quote!({ #std_ok(value) });
                    }

                    let expr =
                        conversions.convert(payload.direction, from_s, to_s, &quote!(value), false);

                    quote! {{
                        #failure::convert(|| {
                            let result = #expr;
                            #std_ok(result)
                        })
                    }}
                });
                let terminator = body.is_none().then(|| quote!(;));

                quote! {
                    /// # Errors
                    ///
                    /// Fails with the error code that the handshake fails as when it doesn't migrate.
                    fn #method_ident(&self, value: #from_t) -> #std_result<#to_t, #duplex_error_code>
                    #body
                    #terminator
                }
            }
            (Some(_), None, Some(from_t), None) => quote! {
                /// # Errors
                ///
                /// Fails with the error code that the handshake fails as when it doesn't migrate.
                fn #method_ident(&self, value: #from_t) -> #std_result<(), #duplex_error_code>;
            },
            (None, Some(_), None, Some(to_t)) => quote! {
                /// # Errors
                ///
                /// Fails with the error code that the handshake fails as when it doesn't migrate.
                fn #method_ident(&self) -> #std_result<#to_t, #duplex_error_code>;
            },
            _ => unreachable!("requires_migration excludes (None, None)"),
        };

        let decode_step = match &from_ty {
            Some(from_t) => quote! {
                let mut reader = C::create_reader(payload, read_minor, false);
                let value = <#from_t as #typecast_decode<C>>::decode(&mut reader)
                    .map_err(#failure::from_codec)?;
                C::verify_end(&reader).map_err(|_| #duplex_error_code::MalformedMessage)?;
            },
            None => quote! {
                if !payload.is_empty() {
                    return ::std::result::Result::Err(#duplex_error_code::MalformedMessage);
                }
            },
        };
        let call_step = match (&from_ty, &to_ty) {
            (Some(_), Some(_)) => quote!(let migrated = self.0.#method_ident(value)?;),
            (Some(_), None) => quote!(self.0.#method_ident(value)?;),
            (None, Some(_)) => quote!(let migrated = self.0.#method_ident()?;),
            (None, None) => unreachable!(),
        };
        let encode_step = match &to_ty {
            Some(to_t) => quote! {
                let mut writer = C::create_writer(#std_vec::new(), write_minor);
                <#to_t as #typecast_encode<C>>::encode(&migrated, &mut writer)
                    .map_err(#failure::from_codec)?;
                #std_ok(C::into_bytes(writer))
            },
            None => quote! {
                let _ = write_minor;
                #std_ok(#std_vec::new())
            },
        };
        let read_minor_param = if from_ty.is_some() {
            quote!(read_minor)
        } else {
            quote!(_read_minor)
        };
        let write_minor_param = if to_ty.is_some() {
            quote!(write_minor)
        } else {
            quote!(_write_minor)
        };

        let impl_method = quote! {
            fn #method_ident(
                &self,
                payload: &[u8],
                #read_minor_param: u16,
                #write_minor_param: u16,
            ) -> #std_result<#std_vec<u8>, #duplex_error_code> {
                #decode_step
                #call_step
                #encode_step
            }
        };

        (trait_method, impl_method, bounds)
    }
}
