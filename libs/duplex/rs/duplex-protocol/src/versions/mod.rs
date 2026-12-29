mod additions;
mod comparison;

use std::fmt::Write;

pub use additions::ProtocolAdditionTable;
use comparison::ProtocolComparison;
use typedef_schema::{
    DefinitionError, Entry, EntryKind, Field, HistoryFileError, Import, MajorFooter,
    NameFingerprint, Rename, Schema, SchemaAdditionRecorder, SchemaLibrary, Version,
    VersionedDefinition,
};

use crate::fingerprint::Fingerprint;
use crate::history::{ProtocolEntryReader, kinds};
use crate::model::{Definition, Protocol, Role, Status};

impl VersionedDefinition for Definition {
    type AdditionTable = ProtocolAdditionTable;

    const EXTENSION: &'static str = "protocol";

    fn parse(source: &str, library: &mut SchemaLibrary) -> Result<Self, DefinitionError> {
        Self::parse_in(source, library)
    }

    fn read_entries(
        version: Version,
        entries: &[Entry],
        footer: &MajorFooter,
        status_footer: &MajorFooter,
        library: &mut SchemaLibrary,
    ) -> Result<Self, HistoryFileError> {
        ProtocolEntryReader::new(entries, footer, status_footer).read(version, library)
    }

    fn add_entries(
        definition: &Self,
        additions: &mut Self::AdditionTable,
        entries: &[Entry],
        minor: u16,
    ) -> Result<(), HistoryFileError> {
        let schema_entries: Vec<_> = entries
            .iter()
            .filter(|entry| {
                entry.kind != EntryKind::FIELD
                    || !matches!(entry.path.split('.').next(), Some("client" | "provider"))
            })
            .cloned()
            .collect();

        SchemaAdditionRecorder::new(&definition.schema).add_entries(
            additions.types_mut(),
            &schema_entries,
            minor,
        )?;

        let new_messages: Vec<_> = entries
            .iter()
            .filter(|entry| entry.kind == kinds::MESSAGE)
            .map(|entry| entry.path.as_str())
            .collect();

        for entry in entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::FIELD)
        {
            let Some(parent) = entry.parent_path() else {
                continue;
            };

            if !matches!(parent.split('.').next(), Some("client" | "provider"))
                || new_messages.contains(&parent)
            {
                continue;
            }

            let field = definition
                .protocol
                .as_ref()
                .and_then(|protocol| {
                    protocol.messages.iter().find_map(|message| {
                        let message_path =
                            format!("{}.{}", message.receiver.keyword(), message.name);

                        if message_path != parent {
                            return None;
                        }

                        message
                            .fields
                            .iter()
                            .find(|field| format!("{parent}.{}", field.name) == entry.path)
                    })
                })
                .ok_or_else(|| {
                    HistoryFileError::reject_entry(&entry.path, "a missing added message field")
                })?;

            additions.types_mut().set_field(field.id, minor);
        }

        for entry in entries.iter().filter(|entry| entry.kind == kinds::MESSAGE) {
            let message = definition
                .protocol
                .as_ref()
                .and_then(|protocol| {
                    protocol.messages.iter().find(|message| {
                        format!("{}.{}", message.receiver.keyword(), message.name) == entry.path
                    })
                })
                .ok_or_else(|| {
                    HistoryFileError::reject_entry(&entry.path, "a missing added message")
                })?;

            additions.set_message(message.receiver, message.id, minor);
        }

        if let Some(protocol) = &definition.protocol {
            for message in &protocol.messages {
                let minor = additions.resolve_message_minor(message);

                additions.set_message(message.receiver, message.id, minor);

                let message_path = format!("{}.{}", message.receiver.keyword(), message.name);

                if !new_messages.contains(&message_path.as_str()) {
                    for field in &message.fields {
                        let minor = additions.types().resolve_field_minor(field);

                        additions.types_mut().set_field(field.id, minor);
                    }
                }
            }
        }

        Ok(())
    }

    fn add_imports(
        definition: &Self,
        previous: Option<&Self::AdditionTable>,
        additions: &mut Self::AdditionTable,
        minor: u16,
    ) {
        SchemaAdditionRecorder::new(&definition.schema).add_imports(
            previous.map(ProtocolAdditionTable::types),
            additions.types_mut(),
            minor,
        );
    }

    fn compare(
        older: &Self,
        old_additions: &ProtocolAdditionTable,
        newer: &Self,
        minor: u16,
    ) -> Result<ProtocolAdditionTable, DefinitionError> {
        ProtocolComparison::resolve_additions(older, old_additions, newer, minor)
    }

    fn compute_fingerprint(&self, additions: &ProtocolAdditionTable) -> u32 {
        Fingerprint::hash_definition(self, additions)
    }

    fn compute_fingerprint_at_revision(
        &self,
        additions: &ProtocolAdditionTable,
        encoding_revision: u32,
    ) -> u32 {
        Fingerprint::hash_definition_at_revision(self, additions, encoding_revision)
    }

    fn name_fingerprint(&self) -> u32 {
        let mut fingerprint = NameFingerprint::default();
        let _ = fingerprint.write_schema(&self.schema);

        if let Some(protocol) = &self.protocol {
            for message in &protocol.messages {
                let _ = write!(fingerprint, "{}", message.name);
                let _ = fingerprint.write_fields(&message.fields);
            }
        }

        fingerprint.into_hash()
    }

    fn find_imports(definition: &Self) -> &[Import] {
        definition.schema.imports()
    }

    fn set_previous_name(&mut self, rename: &Rename) -> Result<(), String> {
        let path: Vec<&str> = rename.path.split('.').collect();
        let role = [Role::Provider, Role::Client]
            .into_iter()
            .find(|role| role.keyword() == path[0]);
        let (Some(role), Some(protocol)) = (role, &mut self.protocol) else {
            return self.schema.set_previous_name(rename);
        };
        let absence_error = || format!("the renamed item `{}` doesn't exist", rename.path);
        let names: Vec<String> = protocol
            .collect_inbound_messages(role)
            .map(|message| message.name.clone())
            .collect();
        let message = protocol
            .messages
            .iter_mut()
            .find(|message| message.receiver == role && message.name == path[1])
            .ok_or_else(absence_error)?;

        match (rename.kind, &path[2..]) {
            (kinds::MESSAGE, []) => {
                let names: Vec<&str> = names.iter().map(String::as_str).collect();

                Schema::verify_previous_name(rename, &names)?;
                message.previous_name = Some(rename.previous_name.clone());

                Ok(())
            }
            (EntryKind::FIELD, [field]) => {
                Schema::set_field_previous_name(rename, &mut message.fields, field)
            }
            _ => Err(absence_error()),
        }
    }

    fn find_schema(definition: &Self) -> &Schema {
        &definition.schema
    }

    fn find_field_mut(&mut self, path: &str) -> Option<&mut Field> {
        let segments: Vec<&str> = path.split('.').collect();
        let role = [Role::Provider, Role::Client]
            .into_iter()
            .find(|role| role.keyword() == segments[0]);
        let (Some(role), Some(protocol), [_, message, field]) =
            (role, &mut self.protocol, segments.as_slice())
        else {
            return self.schema.find_field_mut(path);
        };

        protocol
            .messages
            .iter_mut()
            .find(|item| item.receiver == role && item.name == *message)?
            .fields
            .iter_mut()
            .find(|item| item.name == *field)
    }

    fn find_extension_renames(older: &Self, newer: &Self) -> Vec<(EntryKind, String, Vec<String>)> {
        let (Some(older), Some(newer)) = (&older.protocol, &newer.protocol) else {
            return Vec::new();
        };
        let mut renames = Vec::new();

        for role in [Role::Provider, Role::Client] {
            let names = |protocol: &Protocol| -> Vec<String> {
                protocol
                    .collect_inbound_messages(role)
                    .map(|message| message.name.clone())
                    .collect()
            };
            let (older_names, newer_names) = (names(older), names(newer));
            let new_names: Vec<String> = newer_names
                .iter()
                .filter(|name| !older_names.contains(name))
                .cloned()
                .collect();

            for older_name in older_names
                .iter()
                .filter(|name| !newer_names.contains(name))
            {
                renames.push((
                    kinds::MESSAGE,
                    format!("{}.{older_name}", role.keyword()),
                    new_names.clone(),
                ));
            }
        }

        renames
    }

    fn apply_model(&mut self, model: &Self, version: Version) {
        self.status = model
            .version_statuses
            .iter()
            .find(|(status_version, _)| *status_version == version)
            .map_or(Status::Current, |(_, status)| status.clone());
    }
}
