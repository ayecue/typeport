use duplex_protocol::{
    HealthCheckSetting, MessagePlan, MessageSegment, Plan, ProtocolPlan, Role, SecurityLevel,
    Status,
};
use typecast_binary_cs::Binary;
use typecast_binary_layout_cs::{BinaryLayoutCodec, BinaryStatementBuilder};
use typedef_cs::{CsCode, CsDeclarationBuilder, CsMetadata, CsText};

use crate::bindings::{Exchange, Handshake};

pub(crate) struct DeclarationBuilder<'p, 'd> {
    codec: &'p BinaryStatementBuilder<'p, 'd>,
    types: CsDeclarationBuilder<'p, 'd>,
}

impl<'p, 'd> DeclarationBuilder<'p, 'd> {
    pub(crate) fn new(plan: &'p Plan<'d>, codec: &'p BinaryStatementBuilder<'p, 'd>) -> Self {
        Self {
            codec,
            types: CsDeclarationBuilder::new(plan.definition.schema()),
        }
    }

    pub(crate) fn generate_messages(&self, code: &mut CsCode, protocol: &'p ProtocolPlan<'d>) {
        for message in &protocol.messages {
            code.write_line("");
            self.declare_message(code, message);
        }
    }

    fn declare_message(&self, code: &mut CsCode, message: &'p MessagePlan<'d>) {
        let name = message.message.name.to_pascal_name();
        let codec = message.message.name.to_codec_class_name();
        let metadata = self.types.metadata();
        let properties = self.types.create_properties(&name, &message.message.fields);
        let owner = self.codec.create_owner(name.clone(), &message.body);
        let fields = properties
            .iter()
            .map(|property| {
                format!(
                    "global::Typeport.Duplex.MessageField.Create<{}>({}, {})",
                    property.format_type(),
                    property.field.name.to_string_literal(),
                    metadata.format_tags(&property.field.tags)
                )
            })
            .collect::<Vec<_>>();

        let key = message.message.snapshot_key().map(|field| {
            properties
                .iter()
                .find(|property| std::ptr::eq(property.field, field))
                .expect("validated snapshot field")
        });
        let interfaces = if key.is_some() {
            ", global::Typeport.Duplex.ISnapshotMessage"
        } else {
            ""
        };

        code.write_docs(message.message.docs.lines());
        code.write_block(format!("public sealed class {name} : global::Typeport.Duplex.Message{interfaces}"), |code| {
            let mut arguments = vec![
                    message.message.name.to_string_literal(),
                    format!("id: {}", message.id),
                    format!("since: {}", message.added_minor),
                    format!("sender: global::Typeport.Duplex.Role.{}", Self::to_role_name(message.sender.role)),
                    format!("limit: {}", message.limit),
                    format!("exchange: {}", Exchange::new(message).format_descriptor()),
                    format!("tags: {}", metadata.format_tags(&message.message.tags)),
                    format!("fields: new global::Typeport.Duplex.MessageField[] {{ {} }}", fields.join(", ")),
            ];

            if key.is_some() {
                arguments.push("isSnapshot: true".to_owned());
            }

            CsDeclarationBuilder::write_arguments(
                code,
                "public static readonly global::Typeport.Duplex.MessageType MessageType = new global::Typeport.Duplex.MessageType(",
                arguments,
            );
            code.write_line("");
            CsDeclarationBuilder::write_properties(code, &name, &properties, 0);
            code.write_line("");
            code.write_line("public override global::Typeport.Duplex.MessageType GetMessageType() => MessageType;");
            if let Some(property) = key {
                code.write_line("");
                code.write_line(format!("uint global::Typeport.Duplex.ISnapshotMessage.GetSnapshotKey() => {};", property.name));
            }
        });
        code.write_line("");
        code.write_block(format!("public static class {codec}"), |code| {
            Exchange::new(message).write_payloads(code, self.codec);

            let mut arguments = vec![
                "type".to_owned(),
                "Write".to_owned(),
                "Read".to_owned(),
                CsMetadata::format_create(&name, &properties),
                Exchange::new(message).format_operations(),
            ];

            arguments.extend(properties.iter().map(|property| format!("message => message.{}", property.name)));
            // MessageType reads segment descriptors from this class during initialization.
            // Passing it in also avoids shadowing a message named Read or Write.
            CsDeclarationBuilder::write_arguments(
                code,
                &format!("internal static global::Typeport.Duplex.MessageOperations CreateOperations(global::Typeport.Duplex.MessageType type) => new global::Typeport.Duplex.MessageOperations<{name}>("),
                arguments,
            );
            code.write_line("");
            code.write_block(
                format!(
                    "public static void Write({}, {name} value)",
                    Binary.writer_parameter()
                ),
                |code| {
                    self.codec.reset_locals();
                    self.codec
                        .write_fields(code, &message.body, &owner, "value");
                },
            );
            code.write_line("");
            code.write_block(
                format!("public static {name} Read({})", Binary.reader_parameter()),
                |code| {
                    self.codec.reset_locals();

                    let locals = self.codec.read_fields(code, &message.body, &owner);

                    code.write_line(format!("return new {name}({});", locals.join(", ")));
                },
            );
        });
    }

    pub(crate) fn generate_protocol(&self, code: &mut CsCode, protocol: &ProtocolPlan<'_>) {
        let definition = protocol.protocol;
        let name = definition.name.to_pascal_name();

        code.write_line("");
        code.write_docs(definition.docs.lines());
        code.write_block(format!("public static class {name}"), |code| {
            let handshake = Handshake::new(protocol);

            handshake.write_payloads(code, self.codec);
            code.write_line("public static readonly global::Typeport.Duplex.ProtocolDefinition Definition = new global::Typeport.Duplex.ProtocolDefinition(");

            let mut arguments = vec![
                format!("channel: {}", definition.channel.to_string_literal()),
                format!("channelId: {}u", protocol.channel_id),
                format!("version: new global::Typeport.Duplex.VersionNumber({}, {})", protocol.version.major, protocol.version.minor),
                format!("core: new global::Typeport.Duplex.VersionNumber({}, {})", protocol.core.major, protocol.core.minor),
            ];
            let versions: Vec<String> = protocol
                .versions
                .iter()
                .map(|version| {
                    let (note, unavailable) = match version.status {
                        Status::Current => ("null".to_owned(), false),
                        Status::Deprecation(note) => (note.to_string_literal(), false),
                        Status::Unavailable => ("null".to_owned(), true),
                    };

                    format!("new global::Typeport.Duplex.VersionInfo({}u, {note}, {unavailable})", version.fingerprint)
                })
                .collect();

            arguments.push(format!("versions: new[] {{ {} }}", versions.join(", ")));

            let format_inbound_messages = |role: Role| {
                let messages: Vec<String> = protocol
                    .collect_inbound_messages(role)
                    .map(|message| format!("{}.MessageType", message.message.name.to_pascal_name()))
                    .collect();

                if messages.is_empty() {
                    "global::System.Array.Empty<global::Typeport.Duplex.MessageType>()".to_owned()
                } else {
                    format!("new[] {{ {} }}", messages.join(", "))
                }
            };

            arguments.push(format!(
                "messages: new[] {{ {}, {} }}",
                format_inbound_messages(Role::Client),
                format_inbound_messages(Role::Provider)
            ));

            let security = definition.security.as_ref().map_or_else(
                || "null".to_owned(),
                |security| match security.level {
                    SecurityLevel::Encryption => "global::Typeport.Duplex.SecurityLevel.Encryption".to_owned(),
                    SecurityLevel::Authentication => "global::Typeport.Duplex.SecurityLevel.Authentication".to_owned(),
                },
            );

            arguments.push(format!("security: {security}"));

            let capabilities = if protocol.collect_inbound_messages(Role::Client).next().is_some() {
                "Persistent"
            } else {
                "None"
            };

            arguments.push(format!("requiredCapabilities: global::Typeport.Duplex.Capabilities.{capabilities}"));
            if definition.handshake.is_declared() {
                arguments.push(format!("handshake: {}", handshake.format_descriptor()));
            }

            if let Some(security) = &definition.security {
                arguments.push(format!("requiresSignedBatches: {}", security.is_signed));
            }

            let flavours: Vec<String> = definition
                .flavours
                .iter()
                .map(|flavour| {
                    let health_check = match flavour.health_check {
                        None | Some(HealthCheckSetting::Off) => "null".to_owned(),
                        Some(HealthCheckSetting::On { interval, unhealthy_threshold, close_threshold }) => format!(
                            "global::Typeport.Duplex.HealthCheck.Default.ApplyOverrides({}, {}, {})",
                            Self::format_optional(interval),
                            Self::format_optional(unhealthy_threshold),
                            Self::format_optional(close_threshold)
                        ),
                    };

                    format!(
                        "new global::Typeport.Duplex.Flavour({}, healthCheck: {health_check}, maxMessage: {}, withoutHealthCheck: {}, timeout: {}, streamWindow: {})",
                        flavour.transport.to_string_literal(),
                        Self::format_optional(flavour.max_message),
                        flavour.health_check == Some(HealthCheckSetting::Off),
                        Self::format_optional(flavour.timeout),
                        Self::format_optional(flavour.stream_window)
                    )
                })
                .collect();

            arguments.push(if flavours.is_empty() {
                "flavours: global::System.Array.Empty<global::Typeport.Duplex.Flavour>()".to_owned()
            } else {
                format!("flavours: new[] {{ {} }}", flavours.join(", "))
            });
            arguments.push(format!("tags: {}", self.types.metadata().format_tags(&definition.tags)));

            let count = arguments.len();

            for (index, argument) in arguments.into_iter().enumerate() {
                let end = if index + 1 == count { ");" } else { "," };

                code.write_line(format!("    {argument}{end}"));
            }

            Self::write_binding(code, protocol);
        });
    }

    fn write_binding(code: &mut CsCode, protocol: &ProtocolPlan<'_>) {
        let mut messages = Vec::new();
        let mut payloads = Vec::new();

        for (segment, shape) in [
            ("Open", &protocol.open),
            ("Ack", &protocol.ack),
            ("Refusal", &protocol.refusal),
        ] {
            if shape.is_some() {
                payloads.push(format!("{segment}Operations"));
            }
        }

        for message in &protocol.messages {
            let codec = message.message.name.to_codec_class_name();

            messages.push(format!(
                "{codec}.CreateOperations({}.MessageType)",
                message.message.name.to_pascal_name()
            ));
            for segment in MessageSegment::ALL {
                if message.find_segment(segment).is_some() {
                    payloads.push(format!("{codec}.{}Operations", segment.to_pascal()));
                }
            }
        }

        code.write_line("");
        CsDeclarationBuilder::write_arguments(
            code,
            "public static readonly global::Typeport.Duplex.ProtocolBinding Binding = new global::Typeport.Duplex.ProtocolBinding(",
            vec![
                "Definition".to_owned(),
                format!(
                    "new global::Typeport.Duplex.MessageOperations[] {{ {} }}",
                    messages.join(", ")
                ),
                format!(
                    "new global::Typeport.Duplex.PayloadOperations[] {{ {} }}",
                    payloads.join(", ")
                ),
            ],
        );
    }

    pub(crate) fn to_role_name(role: Role) -> &'static str {
        match role {
            Role::Client => "Client",
            Role::Provider => "Provider",
        }
    }

    pub(crate) fn format_optional(value: Option<u32>) -> String {
        value.map_or_else(|| "null".to_owned(), |value| value.to_string())
    }
}
