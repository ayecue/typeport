use duplex_protocol::{
    HealthCheckSetting, MessagePlan, Plan, ProtocolPlan, Role, SecurityLevel, Status, Symbol,
};
use typecast_binary_cs::Binary;
use typecast_binary_layout_cs::{BinaryLayoutCodec, BinaryStatementBuilder};
use typedef_cs::{CsCode, CsDeclarationBuilder, CsMetadata, CsText};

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

        code.write_docs(message.message.docs.lines());
        code.write_block(format!("public sealed class {name} : global::Typeport.Duplex.Message"), |code| {
            CsDeclarationBuilder::write_arguments(
                code,
                "public static readonly global::Typeport.Duplex.MessageType MessageType = new global::Typeport.Duplex.MessageType(",
                vec![
                    message.message.name.to_string_literal(),
                    format!("id: {}", message.id),
                    format!("since: {}", message.added_minor),
                    format!("sender: global::Typeport.Duplex.Role.{}", Self::to_role_name(message.sender.role)),
                    format!("limit: {}", message.limit),
                    format!("hasResponse: {}", message.has_response()),
                    format!("hasStream: {}", message.stream.is_some() || message.response_stream().is_some()),
                    format!("write: (message, writer) => {codec}.Write(writer, ({name})message)"),
                    format!("read: reader => {codec}.Read(reader)"),
                    format!("tags: {}", metadata.format_tags(&message.message.tags)),
                    format!("fields: {}", metadata.format_field_types(&name, &properties)),
                    format!("create: {}", CsMetadata::format_create(&name, &properties)),
                ],
            );
            code.write_line("");
            CsDeclarationBuilder::write_properties(code, &name, &properties, 0);
            code.write_line("");
            code.write_line("public override global::Typeport.Duplex.MessageType GetMessageType() => MessageType;");
        });
        code.write_line("");
        code.write_block(format!("public static class {codec}"), |code| {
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
                            "global::Typeport.Duplex.HealthCheck.Default.With({}, {}, {})",
                            Self::format_optional(interval),
                            Self::format_optional(unhealthy_threshold),
                            Self::format_optional(close_threshold)
                        ),
                    };

                    format!(
                        "new global::Typeport.Duplex.Flavour({}, healthCheck: {health_check}, maxMessage: {}, withoutHealthCheck: {})",
                        flavour.transport.to_string_literal(),
                        Self::format_optional(flavour.max_message),
                        flavour.health_check == Some(HealthCheckSetting::Off)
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
        });
    }

    pub(crate) fn generate_provider(code: &mut CsCode, protocol: &ProtocolPlan<'_>) {
        let definition = protocol.protocol;
        let protocol_name = definition.name.to_pascal_name();
        let peer = definition.find_peer(Role::Provider);
        let router = Symbol::Router(peer).to_pascal();
        let channel = Symbol::Channel(peer).to_pascal();
        let collect_notifications = |role: Role| {
            protocol.messages.iter().filter(move |message| {
                message.message.receiver == role
                    && !message.has_response()
                    && message.stream.is_none()
            })
        };

        let has_router = collect_notifications(Role::Provider).next().is_some();

        if has_router {
            Self::generate_router(code, &router, collect_notifications(Role::Provider));
        }

        code.write_line("");
        code.write_block(format!("public sealed class {channel} : global::Typeport.Duplex.ProviderChannel"), |code| {
            if has_router {
                code.write_line(format!(
                    "public {channel}(global::Typeport.Duplex.Transport transport, {router} router, global::Typeport.Duplex.ChannelOptions? options = null) : base(transport, {protocol_name}.Definition, router, options) {{ }}"
                ));
            } else {
                code.write_line(format!(
                    "public {channel}(global::Typeport.Duplex.Transport transport, global::Typeport.Duplex.ChannelOptions? options = null) : base(transport, {protocol_name}.Definition, global::Typeport.Duplex.Router.None, options) {{ }}"
                ));
            }

            for message in collect_notifications(Role::Client) {
                code.write_line("");
                code.write_line(format!(
                    "public void Send({} message) => base.Send(message);",
                    message.message.name.to_pascal_name()
                ));
            }
        });
    }
}

impl DeclarationBuilder<'_, '_> {
    fn generate_router<'m>(
        code: &mut CsCode,
        router: &str,
        notifications: impl Iterator<Item = &'m MessagePlan<'m>> + Clone,
    ) {
        code.write_line("");
        code.write_block(
            format!("public abstract class {router} : global::Typeport.Duplex.Router"),
            |code| {
                for message in notifications.clone() {
                    let name = message.message.name.to_pascal_name();

                    code.write_line(format!(
                        "public virtual void {}({name} message) {{ }}",
                        Symbol::Handler(message.message).to_pascal()
                    ));
                    code.write_line("");
                }

                code.write_block(
                    "public override void Notify(global::Typeport.Duplex.Message message)",
                    |code| {
                        code.write_block("switch (message)", |code| {
                            for message in notifications {
                                let name = message.message.name.to_pascal_name();

                                code.write_line(format!(
                                    "case {name} notification: {}(notification); return;",
                                    Symbol::Handler(message.message).to_pascal()
                                ));
                            }
                        });
                    },
                );
            },
        );
    }

    fn to_role_name(role: Role) -> &'static str {
        match role {
            Role::Client => "Client",
            Role::Provider => "Provider",
        }
    }

    fn format_optional(value: Option<u32>) -> String {
        value.map_or_else(|| "null".to_owned(), |value| value.to_string())
    }
}
