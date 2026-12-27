use typedef_schema::{Field, Name};

use crate::model::{Message, Peer, Protocol};

#[cfg(test)]
#[path = "tests/names.rs"]
mod tests;

const PEERS_SUFFIX: &str = "Peer";
const HANDSHAKE_SUFFIX: &str = "Handshake";
const ROUTER_SUFFIX: &str = "Router";
const CHANNEL_SUFFIX: &str = "Channel";
const NOTIFICATION_SUFFIX: &str = "Notification";
const HANDLER_PREFIX: &str = "handle";
const SEND_PREFIX: &str = "send";
const MIGRATION_SUFFIX: &str = "Migration";
const MIGRATE_PREFIX: &str = "migrate";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageSegment {
    Message,
    MessageItem,
    MessageEnd,
    ResponseStart,
    ResponseItem,
    ResponseEnd,
    Failure,
}

impl MessageSegment {
    pub const ALL: [Self; 7] = [
        Self::Message,
        Self::MessageItem,
        Self::MessageEnd,
        Self::ResponseStart,
        Self::ResponseItem,
        Self::ResponseEnd,
        Self::Failure,
    ];

    #[must_use]
    pub fn to_pascal(self) -> &'static str {
        match self {
            Self::Message => "Message",
            Self::MessageItem => "MessageItem",
            Self::MessageEnd => "MessageEnd",
            Self::ResponseStart => "ResponseStart",
            Self::ResponseItem => "ResponseItem",
            Self::ResponseEnd => "ResponseEnd",
            Self::Failure => "Failure",
        }
    }

    #[must_use]
    pub fn describe(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::MessageItem => "message stream item",
            Self::MessageEnd => "message stream end",
            Self::ResponseStart => "response stream start",
            Self::ResponseItem => "response stream item",
            Self::ResponseEnd => "response",
            Self::Failure => "failure",
        }
    }

    #[must_use]
    pub fn is_response(self) -> bool {
        matches!(
            self,
            Self::ResponseStart | Self::ResponseItem | Self::ResponseEnd | Self::Failure
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Symbol<'d> {
    Declaration(&'d str),
    Peers(&'d Protocol),
    Handshake(&'d Protocol),
    Router(&'d Peer),
    Channel(&'d Peer),
    Notification(&'d Peer),
    Handler(&'d Message),
    SendMethod(&'d Message),
    Field(&'d Field),
    Migration(&'d Protocol, u16),
    MigrateMethod(&'d Message, MessageSegment),
}

impl Symbol<'_> {
    #[must_use]
    pub fn name(self) -> Name {
        match self {
            Self::Declaration(name) => Name::from_pascal(name),
            Self::Peers(protocol) => Name::from_pascal(&protocol.name).with_suffix(PEERS_SUFFIX),
            Self::Handshake(protocol) => {
                Name::from_pascal(&protocol.name).with_suffix(HANDSHAKE_SUFFIX)
            }
            Self::Router(peer) => Name::from_pascal(&peer.name).with_suffix(ROUTER_SUFFIX),
            Self::Channel(peer) => Name::from_pascal(&peer.name).with_suffix(CHANNEL_SUFFIX),
            Self::Notification(peer) => {
                Name::from_pascal(&peer.name).with_suffix(NOTIFICATION_SUFFIX)
            }
            Self::Handler(message) => Name::from_pascal(&message.name).with_prefix(HANDLER_PREFIX),
            Self::SendMethod(message) => Name::from_pascal(&message.name).with_prefix(SEND_PREFIX),
            Self::Field(field) => Name::from_snake(&field.name),
            Self::Migration(protocol, major) => Name::from_pascal(&protocol.name)
                .with_suffix(MIGRATION_SUFFIX)
                .with_suffix(&major.to_string()),
            Self::MigrateMethod(message, MessageSegment::Message) => {
                Name::from_pascal(&message.name).with_prefix(MIGRATE_PREFIX)
            }
            Self::MigrateMethod(message, segment) => Name::from_pascal(&message.name)
                .with_prefix(MIGRATE_PREFIX)
                .extend_pascal(segment.to_pascal()),
        }
    }

    #[must_use]
    pub fn to_pascal(self) -> String {
        self.name().to_pascal()
    }
}
