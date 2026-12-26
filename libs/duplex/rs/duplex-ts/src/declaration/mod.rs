mod handshake;
mod message;
mod migration;
mod role;

pub(crate) use handshake::HandshakeClass;
pub(crate) use message::MessageClass;
pub(crate) use migration::{MigrationClass, NEWER, OLDER};

const UNAVAILABLE_METHOD: &str = "createUnavailable";

pub(crate) use role::RoleDeclarationBuilder;
