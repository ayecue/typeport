use duplex_protocol::{Definition, Role};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::Path;
use typedef_rs::{ImportModuleTable, RuntimeImportTable, RuntimeItem};
use typedef_schema::MinorVersionTable;

use crate::runtime::{
    DUPLEX_CHANNEL, DUPLEX_CLIENT, DUPLEX_CORE, DUPLEX_PROVIDER, DUPLEX_TRANSPORT,
};

pub struct Generator<'a> {
    pub(super) major: MinorVersionTable<'a, Definition>,
    pub(super) imports: &'a ImportModuleTable,
    core: Option<TokenStream2>,
    transport: Option<TokenStream2>,
    channel: Option<TokenStream2>,
    client: Option<TokenStream2>,
    provider: Option<TokenStream2>,
}

impl<'a> Generator<'a> {
    #[must_use]
    pub fn new(major: MinorVersionTable<'a, Definition>, imports: &'a ImportModuleTable) -> Self {
        Self {
            major,
            imports,
            core: None,
            transport: None,
            channel: None,
            client: None,
            provider: None,
        }
    }

    #[must_use]
    pub fn with_core(mut self, core: Option<&Path>) -> Self {
        self.core = core.map(|core| quote!(#core));

        self
    }

    #[must_use]
    pub fn with_transport(mut self, transport: Option<&Path>) -> Self {
        self.transport = transport.map(|path| quote!(#path));

        self
    }

    #[must_use]
    pub fn with_channel(mut self, channel: Option<&Path>) -> Self {
        self.channel = channel.map(|path| quote!(#path));

        self
    }

    #[must_use]
    pub fn with_client(mut self, client: Option<&Path>) -> Self {
        self.client = client.map(|path| quote!(#path));

        self
    }

    #[must_use]
    pub fn with_provider(mut self, provider: Option<&Path>) -> Self {
        self.provider = provider.map(|path| quote!(#path));

        self
    }

    pub(super) fn create_runtime(&self) -> RuntimeImportTable {
        let mut runtime = RuntimeImportTable::new();

        for (name, path) in [
            (DUPLEX_CORE, &self.core),
            (DUPLEX_TRANSPORT, &self.transport),
            (DUPLEX_CHANNEL, &self.channel),
            (DUPLEX_CLIENT, &self.client),
            (DUPLEX_PROVIDER, &self.provider),
        ] {
            if let Some(path) = path {
                runtime = runtime.with_root(name, path.clone());
            }
        }

        runtime
    }

    pub(super) fn generate_module(
        runtime: &RuntimeImportTable,
        role: Role,
        body: &TokenStream2,
    ) -> TokenStream2 {
        let package = match role {
            Role::Client => DUPLEX_CLIENT,
            Role::Provider => DUPLEX_PROVIDER,
        };
        let markers = runtime.items(
            [DUPLEX_CORE, DUPLEX_TRANSPORT, DUPLEX_CHANNEL, package]
                .map(|root| RuntimeItem::path(root, "", "GENERATED_CODE_1_0")),
        );
        let uses = runtime.generate_uses();

        quote! {
            #uses
            #(const _: () = #markers;)*
            #body
        }
    }
}
