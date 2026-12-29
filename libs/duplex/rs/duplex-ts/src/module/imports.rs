use duplex_protocol::{Plan, Symbol};
use oxc_ast::ast::Statement;
use typecast_binary_layout::BinaryLayout;
use typecast_binary_layout_ts::{ENCODE_ERROR, ENCODE_FAILURE};
use typecast_binary_ts::{READER_TYPE, TYPECAST_BINARY, WRITER_TYPE};
use typedef_ts::{
    BODY_SYMBOL, FIELD_METADATA_SYMBOL, MEMBER_METADATA_SYMBOL, PATTERN_SYMBOL, RuntimeSymbol,
    TAG_SYMBOL, TYPEDEF_CORE, Ts, VALUE_KIND_SYMBOL,
};

use super::{
    CHANNEL, CLIENT, CORE, Content, DUPLEX_GENERATED_CODE_MARKER, Module, PROVIDER,
    TRANSPORT as TRANSPORT_PACKAGE,
};
use crate::declaration::{NEWER, OLDER, RoleDeclarationBuilder};

pub(crate) const MESSAGE: RuntimeSymbol = RuntimeSymbol::new_value(CORE, "Message");
pub(crate) const VALUE_RESPONSE: RuntimeSymbol =
    RuntimeSymbol::new_type_only(CORE, "ValueResponse");
pub(crate) const STREAM_RESPONSE: RuntimeSymbol =
    RuntimeSymbol::new_type_only(CORE, "StreamResponse");
pub(crate) const STREAM_EXCHANGE: RuntimeSymbol =
    RuntimeSymbol::new_type_only(CORE, "StreamExchange");
pub(crate) const CAPABILITIES: RuntimeSymbol = RuntimeSymbol::new_value(CORE, "Capabilities");
pub(crate) const SECURITY_LEVEL: RuntimeSymbol = RuntimeSymbol::new_value(CORE, "SecurityLevel");
pub(crate) const HANDSHAKE_PAYLOAD_DESCRIPTOR: RuntimeSymbol =
    RuntimeSymbol::new_type_only(CORE, "HandshakePayloadDescriptor");
pub(crate) const ROUTER: RuntimeSymbol = RuntimeSymbol::new_value(CHANNEL, "Router");
pub(crate) const TRANSPORT: RuntimeSymbol =
    RuntimeSymbol::new_type_only(TRANSPORT_PACKAGE, "Transport");
pub(crate) const INBOUND: RuntimeSymbol = RuntimeSymbol::new_type_only(CORE, "Inbound");
pub(crate) const NEXT: RuntimeSymbol = RuntimeSymbol::new_type_only(CHANNEL, "NextHandler");
pub(crate) const REPLY: RuntimeSymbol = RuntimeSymbol::new_type_only(CORE, "Reply");
pub(crate) const ROUTE_CONTEXT: RuntimeSymbol =
    RuntimeSymbol::new_type_only(CHANNEL, "RouteContext");
pub(crate) const ROUTE_RESULT: RuntimeSymbol = RuntimeSymbol::new_type_only(CHANNEL, "RouteResult");
pub(crate) const INCOMING_STREAM: RuntimeSymbol =
    RuntimeSymbol::new_type_only(CHANNEL, "IncomingStream");
pub(crate) const RESPONSE_WRITER: RuntimeSymbol =
    RuntimeSymbol::new_type_only(CHANNEL, "ResponseWriter");
pub(crate) const CLIENT_CHANNEL: RuntimeSymbol = RuntimeSymbol::new_value(CLIENT, "ClientChannel");
pub(crate) const CLIENT_OPTIONS: RuntimeSymbol =
    RuntimeSymbol::new_type_only(CLIENT, "ClientOptions");
pub(crate) const PROVIDER_CHANNEL: RuntimeSymbol =
    RuntimeSymbol::new_value(PROVIDER, "ProviderChannel");
pub(crate) const PROVIDER_OPTIONS: RuntimeSymbol =
    RuntimeSymbol::new_type_only(PROVIDER, "ProviderOptions");
pub(crate) const CHANNEL_ERROR: RuntimeSymbol =
    RuntimeSymbol::new_value(TRANSPORT_PACKAGE, "ChannelError");
pub(crate) const MESSAGE_SEGMENT: RuntimeSymbol = RuntimeSymbol::new_value(CORE, "MessageSegment");
pub(crate) const IMESSAGE: RuntimeSymbol = RuntimeSymbol::new_type_only(CORE, "IMessage");
pub(crate) const MIGRATION: RuntimeSymbol = RuntimeSymbol::new_value(PROVIDER, "Migration");

// Import order must be independent of declaration and traversal order.
const IMPORT_ORDER: &[RuntimeSymbol] = &[
    MESSAGE,
    VALUE_RESPONSE,
    STREAM_RESPONSE,
    STREAM_EXCHANGE,
    CAPABILITIES,
    SECURITY_LEVEL,
    HANDSHAKE_PAYLOAD_DESCRIPTOR,
    ROUTER,
    TRANSPORT,
    INBOUND,
    NEXT,
    REPLY,
    ROUTE_CONTEXT,
    ROUTE_RESULT,
    INCOMING_STREAM,
    RESPONSE_WRITER,
    CLIENT_CHANNEL,
    CLIENT_OPTIONS,
    PROVIDER_CHANNEL,
    PROVIDER_OPTIONS,
    CHANNEL_ERROR,
    MESSAGE_SEGMENT,
    IMESSAGE,
    MIGRATION,
    RuntimeSymbol::new_value(TYPECAST_BINARY, READER_TYPE),
    RuntimeSymbol::new_value(TYPECAST_BINARY, WRITER_TYPE),
    RuntimeSymbol::new_value(TYPECAST_BINARY, ENCODE_ERROR),
    RuntimeSymbol::new_value(TYPECAST_BINARY, ENCODE_FAILURE),
    PATTERN_SYMBOL,
    VALUE_KIND_SYMBOL,
    TAG_SYMBOL,
    BODY_SYMBOL,
    FIELD_METADATA_SYMBOL,
    MEMBER_METADATA_SYMBOL,
];

impl Module<'_> {
    pub(super) fn reserve_names(&self, ts: &Ts<'_>, plan: &Plan<'_>) {
        let protocol = plan
            .protocol
            .as_ref()
            .expect("a protocol module has a protocol");
        let definition = protocol.protocol;

        if let Some(migration) = self.migration {
            ts.reserve_name(OLDER);
            ts.reserve_name(NEWER);
            ts.reserve_name(
                Symbol::Migration(definition, migration.older_versions.major()).to_pascal(),
            );

            return;
        }

        ts.reserve_schema_names(plan.definition.schema());
        ts.reserve_name(&definition.name);
        ts.reserve_name(Symbol::Peers(definition).to_pascal());
        if definition.handshake.is_declared() {
            ts.reserve_name(Symbol::Handshake(definition).to_pascal());
        }

        for message in &protocol.messages {
            ts.reserve_name(&message.message.name);
        }

        if let Content::Role(role) = self.content {
            let role = protocol.select_role(role);
            let peer = role.local_peer();

            ts.reserve_name(Symbol::Channel(peer).to_pascal());
            if RoleDeclarationBuilder::has_router(role) {
                ts.reserve_name(Symbol::Router(peer).to_pascal());
            }
        }
    }

    pub(super) fn generate_imports<'a>(
        &self,
        ts: &Ts<'a>,
        layout: &BinaryLayout<'_>,
    ) -> Vec<Statement<'a>> {
        let mut runtimes = vec![
            (CORE, self.core),
            (TRANSPORT_PACKAGE, self.transport),
            (CHANNEL, self.channel),
        ];

        runtimes.push(match self.content {
            Content::Role(duplex_protocol::Role::Client) => (CLIENT, self.client),
            Content::Role(duplex_protocol::Role::Provider) | Content::Migration => {
                (PROVIDER, self.provider)
            }
        });
        if self.declares_types() {
            runtimes.extend([
                (TYPECAST_BINARY, self.typecast_binary),
                (TYPEDEF_CORE, self.typedef_core),
            ]);
        }

        let mut symbols = ts.list_runtime_symbols();

        symbols.sort_by_key(|symbol| {
            IMPORT_ORDER
                .iter()
                .position(|item| item == symbol)
                .unwrap_or(usize::MAX)
        });

        let mut imports = Vec::new();

        for &(package, source) in &runtimes {
            let names: Vec<_> = symbols
                .iter()
                .filter(|symbol| symbol.package == package)
                .map(|symbol| ts.create_runtime_import(*symbol))
                .collect();

            if !names.is_empty() {
                imports.push(ts.create_import(names, source));
            }
        }

        if let Some(migration) = self.migration {
            imports.push(ts.create_namespace_import(OLDER, migration.older_module));
            imports.push(ts.create_namespace_import(NEWER, migration.newer_module));
        }

        imports.extend(
            ts.create_versioned_marker_imports(&runtimes, |package| match package {
                TYPECAST_BINARY if layout.uses_utf16_le() => typedef_schema::UTF16_LE_MARKER,
                CORE | TRANSPORT_PACKAGE | CHANNEL | CLIENT | PROVIDER => {
                    DUPLEX_GENERATED_CODE_MARKER
                }
                _ => typedef_schema::GENERATED_CODE_MARKER,
            }),
        );

        imports
    }
}
