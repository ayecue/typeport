use duplex_protocol::{Role, SecurityLevel, Status};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::runtime::{STD_INFALLIBLE, TYPEDEF_METADATA, TYPEDEF_TAG};
use typedef_rs::{RustDocumentation, RustIdent, RustMetadata, ToLiteral};
use typedef_schema::TypeShape;

use crate::protocol::ProtocolBuilder;
use crate::runtime::{
    DUPLEX_CAPABILITIES, DUPLEX_CORE_VERSION, DUPLEX_PROTOCOL, DUPLEX_SECURITY_LEVEL,
    DUPLEX_TRANSPORT_FLAVOUR, DUPLEX_VERSION, DUPLEX_VERSION_INFO, DUPLEX_VERSION_STATUS,
};

impl<'a> ProtocolBuilder<'a> {
    pub(in crate::protocol) fn generate_protocol(&self) -> TokenStream2 {
        let [
            duplex_version_status,
            duplex_version_info,
            std_infallible,
            duplex_capabilities,
            duplex_core_version,
            typedef_metadata,
            typedef_tag,
            duplex_protocol,
            duplex_version,
            duplex_transport_flavour,
            duplex_security_level,
        ] = self.type_mapper.rust().runtime().items([
            DUPLEX_VERSION_STATUS,
            DUPLEX_VERSION_INFO,
            STD_INFALLIBLE,
            DUPLEX_CAPABILITIES,
            DUPLEX_CORE_VERSION,
            TYPEDEF_METADATA,
            TYPEDEF_TAG,
            DUPLEX_PROTOCOL,
            DUPLEX_VERSION,
            DUPLEX_TRANSPORT_FLAVOUR,
            DUPLEX_SECURITY_LEVEL,
        ]);
        let plan = self.plan.plan;
        let protocol = self.plan.protocol();
        let docs = protocol.docs.to_doc_attributes();
        let ident = protocol.name.to_pascal_ident();
        let channel = &protocol.channel;
        let tags = RustMetadata::new(
            self.type_mapper.rust().schema(),
            self.type_mapper.rust().runtime(),
        )
        .generate_tags(&protocol.tags);
        let channel_id = plan.channel_id.to_literal();
        let version = self.generate_version(plan.version.major, plan.version.minor);
        let versions = plan.versions.iter().map(|version| {
            let fingerprint = version.fingerprint.to_literal();
            let status = match version.status {
                Status::Current => quote!(#duplex_version_status::Current),
                Status::Deprecation(note) => quote!(#duplex_version_status::Deprecation(#note)),
                Status::Unavailable => quote!(#duplex_version_status::Unavailable),
            };

            quote! { #duplex_version_info { fingerprint: #fingerprint, status: #status } }
        });
        let map_payload = |payload: &Option<TypeShape<'_>>,
                           no_payload: &dyn Fn() -> TokenStream2| {
            payload.as_ref().map_or_else(no_payload, |payload| {
                self.type_mapper.rust().map_type(payload)
            })
        };
        let flavours = protocol
            .flavours
            .iter()
            .map(|flavour| self.generate_flavour(flavour));
        let has_handshake = protocol.handshake.is_declared();
        let provider = (self.plan.role == Role::Provider)
            .then(|| self.generate_provider_protocol(&ident, has_handshake));
        let security_level = quote::format_ident!(
            "{}",
            match protocol.security.map(|security| security.level) {
                None => "None",
                Some(SecurityLevel::Encryption) => "Encryption",
                Some(SecurityLevel::Authentication) => "Authentication",
            }
        );
        let is_signed = protocol.security.is_some_and(|security| security.is_signed);
        let open_type = map_payload(&plan.open, &|| quote!(()));
        let ack = map_payload(&plan.ack, &|| quote!(()));
        let refusal = map_payload(&plan.refusal, &|| quote!(#std_infallible));
        let layouts = self.generate_string_layouts(&[
            ("open", plan.open.as_ref()),
            ("ack", plan.ack.as_ref()),
            ("refusal", plan.refusal.as_ref()),
        ]);
        let capabilities = if plan.collect_inbound_messages(Role::Client).next().is_some() {
            quote!(#duplex_capabilities::PERSISTENT)
        } else {
            quote!(#duplex_capabilities::NONE)
        };
        let core_major = plan.core.major.to_literal();
        let core_minor = (plan.core.minor > 0).then(|| {
            let minor = plan.core.minor.to_literal();

            quote!(&& #duplex_core_version.minor >= #minor)
        });
        let core_message = format!(
            "`{}` builds on the core {}, which this duplex-core doesn't support",
            protocol.name, plan.core
        );

        quote! {
            const _: () = assert!(#duplex_core_version.major == #core_major #core_minor, #core_message);

            #docs
            #[derive(Debug, Clone, Copy)]
            pub struct #ident;

            impl #typedef_metadata for #ident {
                const TAGS: &'static [#typedef_tag] = #tags;
            }

            impl #duplex_protocol for #ident {
                const CHANNEL: &'static str = #channel;
                const CHANNEL_ID: u32 = #channel_id;
                const VERSION: #duplex_version = #version;
                const VERSIONS: &'static [#duplex_version_info] = &[#(#versions),*];
                const FLAVOURS: &'static [#duplex_transport_flavour] = &[#(#flavours),*];
                const HANDSHAKE: bool = #has_handshake;
                #layouts
                const SECURITY: #duplex_security_level = #duplex_security_level::#security_level;
                const SIGNED: bool = #is_signed;
                const REQUIRES: #duplex_capabilities = #capabilities;
                type Open = #open_type;
                type Ack = #ack;
                type Refusal = #refusal;
            }
            #provider
        }
    }

    fn generate_version(&self, major: u16, minor: u16) -> TokenStream2 {
        let duplex_version = self.type_mapper.rust().runtime().item(DUPLEX_VERSION);
        let (major, minor) = (major.to_literal(), minor.to_literal());

        quote!(#duplex_version { major: #major, minor: #minor })
    }
}
