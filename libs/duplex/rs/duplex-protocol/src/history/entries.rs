use serde_json::{Value as Json, json};
use typedef_schema::{Entry, EntryKind, SchemaEntryWriter, TypeCode, TypeRef};

use super::kinds::{
    CORE, HANDSHAKE, MESSAGE, MESSAGE_SETTINGS, PEER, PROTOCOL, PROTOCOL_SETTINGS, STREAM,
};
use crate::model::{
    Definition, Flavour, HealthCheckSetting, Message, Protocol, Response, ResponseBody, Stream,
};

pub const VALUE_BODY: u64 = 0;
pub const STREAM_BODY: u64 = 1;
pub const HEALTH_CHECK_OFF: &str = "off";

pub struct ProtocolEntryWriter<'d> {
    definition: &'d Definition,
    entries: Vec<Entry>,
}

impl<'d> ProtocolEntryWriter<'d> {
    #[must_use]
    pub fn new(definition: &'d Definition) -> Self {
        Self {
            definition,
            entries: Vec::new(),
        }
    }

    #[must_use]
    pub fn into_entries(mut self) -> Vec<Entry> {
        if let Some(core) = self.definition.core() {
            self.entries.push(Entry::new(
                CORE,
                "core",
                vec![json!(core.major), json!(core.minor)],
            ));
        }

        if let Some(protocol) = self.definition.protocol() {
            self.write_protocol(protocol);
        }

        self.entries
            .extend(SchemaEntryWriter::new(self.definition.schema()).into_entries());

        self.entries
    }

    #[must_use]
    pub fn encode_stream(stream: &Stream) -> Json {
        json!([
            stream.start.as_ref().map_or(Json::Null, TypeCode::encode),
            stream.end.as_ref().map_or(Json::Null, TypeCode::encode),
            TypeCode::encode(&stream.item),
            stream.items.min,
            stream.items.max
        ])
    }

    fn write_protocol(&mut self, protocol: &Protocol) {
        self.entries.push(Entry::new(
            PROTOCOL,
            "protocol",
            vec![Json::from(protocol.channel.clone())],
        ));
        self.entries.push(Entry::new(
            PROTOCOL_SETTINGS,
            "protocol",
            vec![
                Json::from(protocol.name.clone()),
                protocol.limit.map_or(Json::Null, Json::from),
                protocol.security.map_or(Json::Null, |security| {
                    json!([security.level.keyword(), security.is_signed])
                }),
                Json::Array(protocol.flavours.iter().map(Self::encode_flavour).collect()),
            ],
        ));
        self.write_tags("protocol", &protocol.tags);

        let payloads = [
            ("open", &protocol.handshake.open),
            ("ack", &protocol.handshake.ack),
            ("refuse", &protocol.handshake.refusal),
        ];

        for (keyword, payload) in payloads {
            if let Some(ty) = payload {
                self.entries.push(Entry::new(
                    HANDSHAKE,
                    format!("protocol.{keyword}"),
                    vec![TypeCode::encode(ty)],
                ));
            }
        }

        let mut peers: Vec<_> = protocol.peers().iter().collect();

        peers.sort_by_key(|peer| (peer.span().line, peer.span().column));
        for peer in peers {
            let role = peer.role.keyword();

            self.entries
                .push(Entry::new(PEER, role, vec![Json::from(peer.name.clone())]));
            for message in protocol.collect_inbound_messages(peer.role) {
                self.write_message(&format!("{role}.{}", message.name), message);
            }
        }
    }

    fn write_message(&mut self, path: &str, message: &Message) {
        let mut attributes = vec![
            message
                .response
                .as_ref()
                .map_or(Json::Null, Self::encode_response),
            Json::from(message.id),
        ];

        if let Some(key) = message.snapshot_key {
            attributes.push(Json::from(key));
        }

        self.entries.push(Entry::new(MESSAGE, path, attributes));
        self.entries.push(Entry::new(
            MESSAGE_SETTINGS,
            path,
            vec![
                message.timeout.map_or(Json::Null, Json::from),
                message.limit.map_or(Json::Null, Json::from),
            ],
        ));
        self.write_tags(path, &message.tags);
        for field in &message.fields {
            let entry = SchemaEntryWriter::create_field_entry(
                self.definition.schema(),
                EntryKind::FIELD,
                path,
                field,
            );
            let field_path = entry.path.clone();

            self.entries.push(entry);
            self.write_tags(&field_path, &field.tags);
        }

        if let Some(stream) = &message.stream {
            self.entries.push(Entry::new(
                STREAM,
                format!("{path}.{}", stream.name),
                vec![Self::encode_stream(&stream.stream)],
            ));
        }
    }

    fn write_tags(&mut self, path: &str, tags: &typedef_schema::TagList) {
        SchemaEntryWriter::write_tags(self.definition.schema(), &mut self.entries, path, tags);
    }

    fn encode_response(response: &Response) -> Json {
        let body = match &response.body {
            ResponseBody::Value(ty) => json!([VALUE_BODY, TypeCode::encode(ty)]),
            ResponseBody::Stream(stream) => json!([STREAM_BODY, Self::encode_stream(stream)]),
        };

        json!([
            body,
            response
                .failure
                .as_ref()
                .map_or(Json::Null, |failure: &TypeRef| TypeCode::encode(failure))
        ])
    }

    fn encode_flavour(flavour: &Flavour) -> Json {
        let health_check = match &flavour.health_check {
            None => Json::Null,
            Some(HealthCheckSetting::Off) => Json::from(HEALTH_CHECK_OFF),
            Some(HealthCheckSetting::On {
                interval,
                unhealthy_threshold,
                close_threshold,
            }) => json!([interval, unhealthy_threshold, close_threshold]),
        };

        json!([
            flavour.transport,
            health_check,
            flavour.stream_window,
            flavour.timeout,
            flavour.max_message
        ])
    }
}
