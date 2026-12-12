mod entries;
pub(crate) mod kinds;
mod reader;
mod statuses;

pub use entries::ProtocolEntryWriter;
pub use reader::ProtocolEntryReader;
use typedef_schema::{
    Entry, EntryKind, HistoryDefinition, HistoryFileError, MajorFooter, Schema, TagList, Version,
};

use crate::model::Definition;

impl HistoryDefinition for Definition {
    fn to_entries(&self) -> Vec<Entry> {
        ProtocolEntryWriter::new(self).into_entries()
    }

    fn to_footer(&self) -> MajorFooter {
        let mut footer = self.schema.to_footer();

        if let Some(protocol) = &self.protocol {
            footer.push_item(&self.schema, "protocol", &protocol.docs, &protocol.tags);

            let mut peers: Vec<_> = protocol.peers.iter().collect();

            peers.sort_by_key(|peer| (peer.span.line, peer.span.column));

            for peer in peers {
                footer.push_item(
                    &self.schema,
                    peer.role.keyword(),
                    &peer.docs,
                    &TagList::default(),
                );
            }

            for message in &protocol.messages {
                let path = format!("{}.{}", message.receiver.keyword(), message.name);

                footer.push_item(&self.schema, &path, &message.docs, &message.tags);

                for field in &message.fields {
                    let path = format!("{path}.{}", field.name);

                    footer.push_item(&self.schema, &path, &field.docs, &field.tags);
                }

                if let Some(stream) = &message.stream {
                    let path = format!("{path}.{}", stream.name);

                    footer.push_item(&self.schema, &path, &stream.docs, &TagList::default());
                }
            }
        }

        footer.extension = crate::model::Status::encode_footer_extension(&self.version_statuses);

        footer
    }

    fn complete_footer(&self, footer: &mut MajorFooter, versions: &[Version]) {
        let statuses: Vec<_> = versions
            .iter()
            .map(|version| {
                let status = self
                    .version_statuses
                    .iter()
                    .find(|(current, _)| current == version)
                    .map(|(_, status)| status.clone())
                    .unwrap_or_default();

                (*version, status)
            })
            .collect();

        footer.extension = crate::model::Status::encode_footer_extension(&statuses);
    }

    fn show_footer_extension(extension: &[u8]) -> Result<Vec<String>, HistoryFileError> {
        Ok(crate::model::Status::decode_footer_extension(extension)?
            .into_iter()
            .map(|(version, status)| {
                let status = match status {
                    crate::model::Status::Current => "current".to_owned(),
                    crate::model::Status::Unavailable => "unavailable".to_owned(),
                    crate::model::Status::Deprecation(message) => {
                        format!("deprecated: {message}")
                    }
                };

                format!("{version}: {status}")
            })
            .collect())
    }

    fn normalize_entries(entries: &mut [Entry]) {
        typedef_schema::SchemaEntryWriter::normalize_entries(entries);

        let mut ids = std::collections::HashMap::new();

        for entry in entries
            .iter_mut()
            .filter(|entry| entry.kind == kinds::MESSAGE)
        {
            let role = entry.path.split('.').next().unwrap_or_default().to_owned();
            let id = ids.entry(role).or_insert(0);
            let value = entry.attribute(1).as_u64().unwrap_or(*id);

            if entry.attributes.len() <= 1 {
                entry.attributes.resize(2, serde_json::Value::Null);
            }

            entry.attributes[1] = serde_json::Value::from(value);
            *id += 1;
        }
    }

    fn normalize_patch_entries(entries: &mut [Entry], full: &[Entry]) {
        typedef_schema::SchemaEntryWriter::normalize_patch_entries(entries, full);

        for entry in entries
            .iter_mut()
            .filter(|entry| entry.kind == kinds::MESSAGE)
        {
            if let Some(current) = full
                .iter()
                .find(|candidate| candidate.kind == kinds::MESSAGE && candidate.path == entry.path)
            {
                if entry.attributes.len() <= 1 {
                    entry.attributes.resize(2, serde_json::Value::Null);
                }

                entry.attributes[1] = current.attribute(1).clone();
            }
        }
    }

    fn is_setting(kind: EntryKind) -> bool {
        kind == EntryKind::IMPORT || kinds::SETTINGS.contains(&kind)
    }

    fn describe_kind(kind: EntryKind) -> &'static str {
        match kind {
            kinds::CORE => "core",
            kinds::PROTOCOL => "protocol",
            kinds::PROTOCOL_SETTINGS => "protocol settings",
            kinds::HANDSHAKE => "handshake",
            kinds::PEER => "peer",
            kinds::MESSAGE => "message",
            kinds::MESSAGE_SETTINGS => "message settings",
            kinds::STREAM => "stream",
            _ => Schema::describe_kind(kind),
        }
    }
}
