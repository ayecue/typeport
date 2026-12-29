mod migration;
mod protocol;

pub use migration::{
    HandshakeMigration, HandshakePayloadMigration, MessageMigration, MigrationPlan,
    MigrationPlanError,
};
pub use protocol::{
    MessagePlan, ProtocolPlan, ResponseBodyPlan, ResponsePlan, RolePlan, StreamPlan, VersionPlan,
};
use typecast_binary_layout::BinaryLayout;
use typedef_schema::{ImportMinorTable, MinorVersionTable, TypeRef};

use crate::model::Definition;
use crate::names::MessageSegment;

/// A payload of imported types that the protocol encodes at its own minor instead of the import's.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{payload} uses types of {}, which the protocol imports at a minor other than its own, but is encoded at the protocol's minor; declare it as a field of a struct of the protocol",
    .schemas.iter().map(|schema| format!("`{schema}`")).collect::<Vec<_>>().join(" and ")
)]
pub struct ImportMinorError {
    pub payload: String,
    pub schemas: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan<'d> {
    pub definition: &'d Definition,
    pub encoding_revision: u32,
    pub layout: BinaryLayout<'d>,
    pub protocol: Option<ProtocolPlan<'d>>,
}

impl<'d> Plan<'d> {
    #[must_use]
    pub fn new(major: MinorVersionTable<'d, Definition>) -> Self {
        let latest_minor = major.latest();
        let definition = &latest_minor.definition;
        let encoding_revision = latest_minor.encoding_revision;
        let mut layout = BinaryLayout::at_revision(
            &definition.schema,
            latest_minor.additions.types(),
            encoding_revision,
        )
        .expect("the history's encoding revision is supported");

        if let Some(protocol) = definition.protocol() {
            let handshake = &protocol.handshake;

            for ty in [&handshake.open, &handshake.ack, &handshake.refusal]
                .into_iter()
                .flatten()
            {
                layout.add_payload(ty);
            }

            for message in protocol.messages() {
                for ty in message.types() {
                    layout.add_payload(ty);
                }
            }
        }

        Self {
            definition,
            encoding_revision,
            protocol: definition
                .protocol()
                .map(|protocol| ProtocolPlan::new(major, &layout, protocol)),
            layout,
        }
    }

    pub fn verify_import_minors(&self) -> Result<(), ImportMinorError> {
        let Some(protocol) = &self.protocol else {
            return Ok(());
        };
        let table = ImportMinorTable::new(self.layout.schema(), self.layout.additions());
        let handshake = &protocol.protocol.handshake;
        let payloads = [
            ("the open payload", &handshake.open),
            ("the ack payload", &handshake.ack),
            ("the refusal payload", &handshake.refusal),
        ];

        for (payload_description, ty) in payloads {
            if let Some(ty) = ty.as_ref().filter(|ty| table.find(ty).is_some()) {
                return Err(self.create_import_minor_error(payload_description, ty));
            }
        }

        for message in &protocol.messages {
            for segment in MessageSegment::ALL {
                if let Some(ty) = message
                    .find_segment_type(segment)
                    .filter(|ty| table.find(ty).is_some())
                {
                    return Err(self.create_import_minor_error(
                        &format!("the {} of `{}`", segment.describe(), message.message.name),
                        ty,
                    ));
                }
            }
        }

        Ok(())
    }

    fn create_import_minor_error(&self, payload: &str, ty: &TypeRef) -> ImportMinorError {
        ImportMinorError {
            payload: payload.to_owned(),
            schemas: self
                .layout
                .schema()
                .find_type_origins(ty)
                .keys()
                .map(ToString::to_string)
                .collect(),
        }
    }
}
