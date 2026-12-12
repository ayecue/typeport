use typedef_schema::{DefinitionError, TagPlace};

use super::ConstraintTable;
use crate::model::{Message, Protocol};

impl ConstraintTable<'_> {
    pub(super) fn verify_protocol_tags(&self, protocol: &Protocol) -> Result<(), DefinitionError> {
        self.schema
            .verify_tags_of(&protocol.tags, TagPlace::Extension(Protocol::TAG_PLACE))?;
        for message in &protocol.messages {
            self.schema
                .verify_tags_of(&message.tags, TagPlace::Extension(Message::TAG_PLACE))?;
            self.schema.verify_field_tags(&message.fields)?;
        }

        Ok(())
    }
}
