use typedef_rs::RuntimeItem;

pub const DUPLEX_CORE: &str = "duplex_core";
pub const DUPLEX_CAPABILITIES: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Capabilities");
pub const DUPLEX_CHANNEL: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Channel");
pub const DUPLEX_CORE_VERSION: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "CORE");
pub const DUPLEX_DISPATCH: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Dispatch");
pub const DUPLEX_DRIVER: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Driver");
pub const DUPLEX_ERROR_CODE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "ErrorCode");
pub const DUPLEX_EXCHANGE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Exchange");
pub const DUPLEX_HEALTH_CHECK: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "HealthCheck");
pub const DUPLEX_HEALTH_CHECK_SETTING: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "HealthCheckSetting");
pub const DUPLEX_INBOUND_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "InboundMessage");
pub const DUPLEX_INBOUND_NOTIFICATION: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "InboundNotification");
pub const DUPLEX_INCOMING_STREAM: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "IncomingStream");
pub const DUPLEX_MESSAGE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Message");
pub const DUPLEX_MESSAGE_REQUIREMENT_TABLE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "MessageRequirementTable");
pub const DUPLEX_MESSAGE_SEGMENT: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "MessageSegment");
pub const DUPLEX_MIGRATION: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Migration");
pub const DUPLEX_NEXT_MESSAGE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "NextMessage");
pub const DUPLEX_NEXT_NOTIFICATION: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "NextNotification");
pub const DUPLEX_NO_RESPONSE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "NoResponse");
pub const DUPLEX_NOTIFICATION_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "NotificationMessage");
pub const DUPLEX_OUTBOUND_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "OutboundMessage");
pub const DUPLEX_PEER: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Peer");
pub const DUPLEX_PENDING_CONNECTION: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "PendingConnection");
pub const DUPLEX_PROTOCOL: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Protocol");
pub const DUPLEX_REQUEST_MESSAGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "RequestMessage");
pub const DUPLEX_RESPONDER: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Responder");
pub const DUPLEX_ROLE: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Role");
pub const DUPLEX_SECURITY_LEVEL: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "SecurityLevel");
pub const DUPLEX_STREAM_EXCHANGE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "StreamExchange");
pub const DUPLEX_STREAM_RESPONDER: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "StreamResponder");
pub const DUPLEX_STREAM_RESPONSE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "StreamResponse");
pub const DUPLEX_TRANSPORT_FLAVOUR: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "TransportFlavour");
pub const DUPLEX_VALUE_RESPONSE: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "ValueResponse");
pub const DUPLEX_VERSION: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "Version");
pub const DUPLEX_VERSION_INFO: RuntimeItem = RuntimeItem::import(DUPLEX_CORE, "", "VersionInfo");
pub const DUPLEX_VERSION_STATUS: RuntimeItem =
    RuntimeItem::import(DUPLEX_CORE, "", "VersionStatus");
pub const DUPLEX_ERROR: RuntimeItem = RuntimeItem::path(DUPLEX_CORE, "", "Error");
