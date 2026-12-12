use typedef_schema::{DefinitionError, NameTable, ReservedName};

use super::ConstraintTable;
use crate::names::Symbol;
use crate::syntax::{RESULT, STREAM};

impl ConstraintTable<'_> {
    pub(super) const RESERVED_NAMES: &'static [ReservedName] = &[
        ReservedName {
            name: RESULT,
            role: "a keyword of responses",
        },
        ReservedName {
            name: STREAM,
            role: "a keyword of responses",
        },
    ];

    pub(super) fn verify_protocol_names(
        &self,
        names: &mut NameTable,
    ) -> Result<(), DefinitionError> {
        let Some(protocol) = &self.definition.protocol else {
            return Ok(());
        };

        names.declare(&protocol.name, protocol.span)?;
        names.declare(&Symbol::Peers(protocol).to_pascal(), protocol.span)?;
        names.declare(&Symbol::Handshake(protocol).to_pascal(), protocol.span)?;
        for peer in &protocol.peers {
            names.declare(&peer.name, peer.span)?;
            names.declare(&Symbol::Router(peer).to_pascal(), peer.span)?;
            names.declare(&Symbol::Channel(peer).to_pascal(), peer.span)?;
            names.declare(&Symbol::Notification(peer).to_pascal(), peer.span)?;
        }

        for message in &protocol.messages {
            names.declare(&message.name, message.span)?;
        }

        Ok(())
    }
}
