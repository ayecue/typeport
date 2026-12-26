use duplex_protocol::{MigrationPlan, Role, Symbol};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::Ident;
use typecast_rs::runtime::{TYPECAST_CODEC, TYPECAST_DECODE, TYPECAST_ENCODE};
use typedef_rs::runtime::STD_SOME;
use typedef_rs::{ImportModuleTable, RuntimeImportTable, RustIdent, RustMigrationBuilder};

use super::Side;
use crate::runtime::{
    DUPLEX_DRIVER, DUPLEX_MIGRATION, DUPLEX_PEER, PROVIDER_BUILDER, PROVIDER_SIDE,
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
        let methods: Vec<TokenStream2> = segment_rewrites
            .iter()
            .map(|segment_rewrite| self.generate_method(segment_rewrite, &conversions))
            .collect();
        let type_methods = conversions.generate_methods(&self.plan.resolve_conversions());
        let migration_cases: Vec<TokenStream2> = segment_rewrites
            .iter()
            .map(|segment_rewrite| self.generate_rewrite_case(segment_rewrite))
            .chain(self.generate_passthrough_cases())
            .collect();
        let codec_bounds: Vec<TokenStream2> = segment_rewrites
            .iter()
            .map(|segment_rewrite| {
                let (from_type, to_type) = self.generate_types(segment_rewrite);

                quote! {
                    #from_type: #typecast_decode<C>,
                    #to_type: #typecast_encode<C>,
                }
            })
            .collect();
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
            }
        }
    }
}
