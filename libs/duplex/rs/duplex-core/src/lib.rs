mod channel;
mod codec;
mod connection_id;
mod definition;
mod dispatch;
mod driver;
mod error;
mod error_code;
mod frame;
mod hub;
mod keys;
mod migration;
mod protocol;
#[cfg(feature = "security")]
mod security;
mod transport;

pub use channel::{
    Bundle, Channel, ChannelOptions, CloseFuture, ConnectionActive, ConnectionEnd,
    ConnectionFailure, ConnectionInit, ConnectionState, DEFAULT_MAX_MESSAGE, DEFAULT_STREAM_WINDOW,
    HandlerAlreadyRegistered, Health, HealthCheck, HealthCheckSetting, HookId, IncomingStream,
    ItemWriter, Limits, NextMessage, NextNotification, PendingConnection, PendingResponse,
    Responder, ResponseStream, SendOptions, StreamResponder, StreamWriter, TransportFlavour,
    VersionConflict, VersionRefusal, VersionSubject,
};
pub use codec::{InboundMessage, InboundNotification, OutboundMessage, ProtocolCodec};
pub use connection_id::ConnectionId;
pub use definition::{CORE, ErrorCode, Requirement, Role, Version, Violation};
pub use dispatch::{Dispatch, ResponderOf};
pub use driver::{Capabilities, Driver, TimerOf};
pub use error::{DecodeFailure, EncodeFailure, Error};
pub use hub::Hub;
pub use migration::Migration;
pub use protocol::{
    Exchange, ExchangeCodec, Message, MessageRequirementTable, MessageSegment, NoResponse,
    NotificationMessage, Peer, Protocol, RequestMessage, SecurityLevel, StreamExchange,
    StreamResponse, ValueResponse, VersionInfo, VersionStatus,
};
#[cfg(feature = "security")]
pub use security::{EntropyUnavailable, Security, SecurityRole};
pub use transport::{Port, PortReceiver, PortSender, Relay, Transport, WeakTransport};

/// Generated bindings for runtime contract 0.1 reference this constant.
pub const GENERATED_CODE_0_1: () = ();

/// Required by generated bindings with borrowed requests or UTF-16LE strings.
pub const GENERATED_CODE_0_6: () = ();
