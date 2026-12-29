use typedef_rs::RuntimeItem;

pub const DUPLEX_CORE: &str = "duplex_core";
pub const DUPLEX_TRANSPORT: &str = "duplex_transport";
pub const DUPLEX_CHANNEL: &str = "duplex_channel";
pub const DUPLEX_CLIENT: &str = "duplex_client";
pub const DUPLEX_PROVIDER: &str = "duplex_provider";
pub const CLIENT_BUILDER: RuntimeItem = RuntimeItem::path(DUPLEX_CLIENT, "", "Client");
pub const PROVIDER_BUILDER: RuntimeItem = RuntimeItem::path(DUPLEX_PROVIDER, "", "Provider");
pub const CLIENT_CHANNEL: RuntimeItem = RuntimeItem::import(DUPLEX_CLIENT, "", "ClientChannel");
pub const PROVIDER_CHANNEL: RuntimeItem =
    RuntimeItem::import(DUPLEX_PROVIDER, "", "ProviderChannel");
pub const PROVIDER_PROTOCOL: RuntimeItem =
    RuntimeItem::path(DUPLEX_PROVIDER, "", "ProviderProtocol");
pub const DECLARED_HANDSHAKE: RuntimeItem =
    RuntimeItem::path(DUPLEX_PROVIDER, "", "DeclaredHandshake");
pub const CLIENT_SIDE: RuntimeItem = RuntimeItem::path(DUPLEX_CORE, "", "ClientSide");
pub const PROVIDER_SIDE: RuntimeItem = RuntimeItem::path(DUPLEX_CORE, "", "ProviderSide");
pub const DUPLEX_CAPABILITIES: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Capabilities");
pub const DUPLEX_CORE_VERSION: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "CORE");
pub const DUPLEX_DISPATCH: RuntimeItem = RuntimeItem::import(DUPLEX_CHANNEL, "", "Dispatch");
pub const DUPLEX_DRIVER: RuntimeItem = RuntimeItem::import(DUPLEX_TRANSPORT, "", "Driver");
pub const DUPLEX_ERROR_CODE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "ErrorCode");
pub const DUPLEX_EXCHANGE: RuntimeItem = RuntimeItem::import(DUPLEX_CHANNEL, "", "Exchange");
pub const DUPLEX_HEALTH_CHECK: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "HealthCheck");
pub const DUPLEX_HEALTH_CHECK_SETTING: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "HealthCheckSetting");
pub const DUPLEX_INBOUND_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "InboundMessage");
pub const DUPLEX_INBOUND_NOTIFICATION: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "InboundNotification");
pub const DUPLEX_INCOMING_STREAM: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "IncomingStream");
pub const DUPLEX_MESSAGE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Message");
pub const DUPLEX_MESSAGE_REQUIREMENT_TABLE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "MessageRequirementTable");
pub const DUPLEX_MESSAGE_SEGMENT: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "MessageSegment");
pub const DUPLEX_MIGRATION: RuntimeItem = RuntimeItem::path(DUPLEX_PROVIDER, "", "Migration");
pub const DUPLEX_MIGRATION_FAILURE: RuntimeItem =
    RuntimeItem::import(DUPLEX_PROVIDER, "", "MigrationFailure");
pub const DUPLEX_NEXT_MESSAGE: RuntimeItem = RuntimeItem::import(DUPLEX_CHANNEL, "", "NextMessage");
pub const DUPLEX_NEXT_NOTIFICATION: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "NextNotification");
pub const DUPLEX_NO_RESPONSE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "NoResponse");
pub const DUPLEX_NOTIFICATION_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "NotificationMessage");
pub const DUPLEX_SNAPSHOT_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "SnapshotMessage");
pub const DUPLEX_OUTBOUND_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "OutboundMessage");
pub const DUPLEX_PEER: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Peer");
pub const DUPLEX_PENDING_CONNECTION: RuntimeItem =
    RuntimeItem::path(DUPLEX_PROVIDER, "", "PendingConnection");
pub const DUPLEX_PROTOCOL: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Protocol");
pub const DUPLEX_REQUEST_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "RequestMessage");
pub const DUPLEX_RESPONDER: RuntimeItem = RuntimeItem::import(DUPLEX_CHANNEL, "", "Responder");
pub const DUPLEX_ROLE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Role");
pub const DUPLEX_SECURITY_LEVEL: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "SecurityLevel");
pub const DUPLEX_STREAM_EXCHANGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "StreamExchange");
pub const DUPLEX_STREAM_RESPONDER: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "StreamResponder");
pub const DUPLEX_STREAM_RESPONSE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "StreamResponse");
pub const DUPLEX_TRANSPORT_FLAVOUR: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "TransportFlavour");
pub const DUPLEX_VALUE_RESPONSE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CHANNEL, "", "ValueResponse");
pub const DUPLEX_VERSION: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Version");
pub const DUPLEX_VERSION_INFO: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "VersionInfo");
pub const DUPLEX_VERSION_STATUS: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "VersionStatus");
pub const DUPLEX_ERROR: RuntimeItem = RuntimeItem::path(DUPLEX_TRANSPORT, "", "Error");
