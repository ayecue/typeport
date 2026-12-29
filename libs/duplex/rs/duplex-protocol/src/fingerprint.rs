use std::fmt::{self, Write};

use typedef_schema::{CURRENT_ENCODING_REVISION, TypeFingerprint};

use crate::model::{Definition, ResponseBody, Role, Stream};
use crate::versions::ProtocolAdditionTable;

#[cfg(test)]
#[path = "tests/fingerprint.rs"]
mod tests;

pub(crate) struct Fingerprint<'d> {
    definition: &'d Definition,
    additions: &'d ProtocolAdditionTable,
    types: TypeFingerprint<'d>,
}

impl<'d> Fingerprint<'d> {
    pub(crate) fn hash_definition(
        definition: &'d Definition,
        additions: &'d ProtocolAdditionTable,
    ) -> u32 {
        Self::hash_definition_at_revision(definition, additions, CURRENT_ENCODING_REVISION)
    }

    pub(crate) fn hash_definition_at_revision(
        definition: &'d Definition,
        additions: &'d ProtocolAdditionTable,
        encoding_revision: u32,
    ) -> u32 {
        if definition.protocol.is_none() {
            return TypeFingerprint::hash_schema_at_revision(
                &definition.schema,
                additions.types(),
                encoding_revision,
            );
        }

        let mut fingerprint = Self {
            definition,
            additions,
            types: TypeFingerprint::at_revision(
                &definition.schema,
                additions.types(),
                encoding_revision,
            ),
        };
        let _ = fingerprint.write_definition();

        fingerprint.types.into_hash()
    }

    fn write_definition(&mut self) -> fmt::Result {
        let Some(protocol) = &self.definition.protocol else {
            return Ok(());
        };

        writeln!(self.types, "channel {:?}", protocol.channel)?;

        let handshake = &protocol.handshake;

        for (keyword, payload) in [
            ("open", &handshake.open),
            ("ack", &handshake.ack),
            ("refuse", &handshake.refusal),
        ] {
            write!(self.types, "{keyword} ")?;
            match payload {
                Some(ty) => self.types.write_type(ty)?,
                None => write!(self.types, "-")?,
            }

            writeln!(self.types)?;
        }

        for role in Role::ALL {
            writeln!(self.types, "{}:", role.keyword())?;
            for message in protocol.collect_inbound_messages(role) {
                write!(
                    self.types,
                    "message@{} ",
                    self.additions.resolve_message_minor(message)
                )?;
                self.types.write_fields(&message.fields)?;
                if let Some(key) = message.snapshot_key {
                    write!(self.types, " snapshot@{key}")?;
                }

                if let Some(field) = &message.stream {
                    write!(self.types, " ~")?;
                    self.write_stream(&field.stream)?;
                }

                if let Some(response) = &message.response {
                    write!(self.types, " -> ")?;
                    match &response.body {
                        ResponseBody::Value(ty) => self.types.write_type(ty)?,
                        ResponseBody::Stream(stream) => self.write_stream(stream)?,
                    }

                    if let Some(failure) = &response.failure {
                        write!(self.types, " ! ")?;
                        self.types.write_type(failure)?;
                    }
                }

                writeln!(self.types)?;
            }
        }

        Ok(())
    }

    fn write_stream(&mut self, stream: &'d Stream) -> fmt::Result {
        write!(self.types, "stream(")?;
        for value in [&stream.start, &stream.end] {
            match value {
                Some(ty) => self.types.write_type(ty)?,
                None => write!(self.types, "_")?,
            }

            write!(self.types, ",")?;
        }

        write!(self.types, ")<")?;
        self.types.write_type(&stream.item)?;

        write!(self.types, ">")
    }
}
