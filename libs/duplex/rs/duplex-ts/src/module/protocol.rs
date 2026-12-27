use duplex_protocol::{
    Flavour, HealthCheckSetting, ProtocolPlan, Role, SecurityLevel, Status, Symbol,
};
use oxc_ast::ast::{Expression, Statement};
use oxc_span::SPAN;
use typecast_binary_layout_ts::BinaryStatementBuilder;
use typedef_ts::{EnumMember, Ts, TsMetadata};

use super::Module;
use super::imports::{CAPABILITIES, SECURITY_LEVEL};
use crate::declaration::{HandshakeClass, MessageClass};

impl Module<'_> {
    pub(super) fn generate_protocol_declarations<'t>(
        ts: &'t Ts<'t>,
        codec: &'t BinaryStatementBuilder<'t, 't>,
        plan: &ProtocolPlan<'_>,
        role: Role,
    ) -> Vec<Statement<'t>> {
        let protocol = plan.protocol;
        let peers = Symbol::Peers(protocol).to_pascal();
        let members = protocol
            .peers()
            .iter()
            .map(|peer| EnumMember {
                span: oxc_span::SPAN,
                name: peer.name.clone(),
                value: u32::from(peer.role.id()),
            })
            .collect();
        let mut statements = vec![ts.create_enumeration(SPAN, &peers, members)];

        for message in &plan.messages {
            statements.extend(MessageClass::new(ts, codec, plan, message).generate_declaration());
        }

        let handshake = protocol.handshake.is_declared().then(|| {
            statements.push(HandshakeClass::new(ts, codec, plan).generate_declaration(role));

            ts.create_id(&Symbol::Handshake(protocol).to_pascal())
        });
        let create_version_object = |major: u16, minor: u16| {
            ts.create_object(vec![
                ("major", ts.create_number_literal(major)),
                ("minor", ts.create_number_literal(minor)),
            ])
        };
        let versions = plan
            .versions
            .iter()
            .map(|version| {
                let mut properties =
                    vec![("fingerprint", ts.create_number_literal(version.fingerprint))];

                match version.status {
                    Status::Current => {}
                    Status::Deprecation(note) => {
                        properties.push(("deprecationNote", ts.create_string_literal(note)));
                    }
                    Status::Unavailable => {
                        properties.push(("unsupported", ts.create_boolean_literal(true)));
                    }
                }

                ts.create_object(properties)
            })
            .collect();
        let inbound_messages = Role::ALL
            .map(|role| {
                ts.create_array_literal(
                    plan.collect_inbound_messages(role)
                        .map(|message| ts.create_id(&message.message.name))
                        .collect(),
                )
            })
            .into_iter()
            .collect();
        let mut properties = vec![
            ("channel", ts.create_string_literal(&protocol.channel)),
            ("channelId", ts.create_number_literal(plan.channel_id)),
            (
                "version",
                create_version_object(plan.version.major, plan.version.minor),
            ),
            (
                "core",
                create_version_object(plan.core.major, plan.core.minor),
            ),
            ("versions", ts.create_array_literal(versions)),
            (
                "peers",
                ts.create_array_literal(
                    protocol
                        .peers()
                        .iter()
                        .map(|peer| ts.create_path(&format!("{peers}.{}", peer.name)))
                        .collect(),
                ),
            ),
            ("messages", ts.create_array_literal(inbound_messages)),
        ];

        properties.extend(handshake.map(|handshake| ("handshake", handshake)));
        properties.push((
            "tags",
            TsMetadata::new(codec.types(), codec.layout().schema()).generate_tags(&protocol.tags),
        ));
        if plan.collect_inbound_messages(Role::Client).next().is_some() {
            properties.push((
                "requiredCapabilities",
                ts.create_member(ts.create_id(ts.import_runtime(CAPABILITIES)), "PERSISTENT"),
            ));
        }

        if let Some(security) = protocol.security {
            properties.push((
                "security",
                ts.create_member(
                    ts.create_id(ts.import_runtime(SECURITY_LEVEL)),
                    match security.level {
                        SecurityLevel::Encryption => "Encrypted",
                        SecurityLevel::Authentication => "Authenticated",
                    },
                ),
            ));
            if security.is_signed {
                properties.push(("signed", ts.create_boolean_literal(true)));
            }
        }

        if !protocol.flavours.is_empty() {
            let flavours = protocol
                .flavours
                .iter()
                .map(|flavour| {
                    (
                        flavour.transport.as_str(),
                        Self::generate_flavour(ts, flavour),
                    )
                })
                .collect();

            properties.push(("flavours", ts.create_object(flavours)));
        }

        let constant = ts.create_as_const(ts.create_object(properties));

        statements.push(ts.create_exported_const(
            ts.attach_docs(&protocol.docs),
            &protocol.name,
            constant,
        ));

        statements
    }

    pub(super) fn generate_flavour<'a>(ts: &Ts<'a>, flavour: &Flavour) -> Expression<'a> {
        let health_check = flavour.health_check.map(|health_check| match health_check {
            HealthCheckSetting::Off => ts.create_boolean_literal(false),
            HealthCheckSetting::On {
                interval,
                unhealthy_threshold,
                close_threshold,
            } => ts.create_object(
                [
                    ("interval", interval),
                    ("unhealthyThreshold", unhealthy_threshold),
                    ("closeThreshold", close_threshold),
                ]
                .into_iter()
                .filter_map(|(name, value)| Some((name, ts.create_number_literal(value?))))
                .collect(),
            ),
        });
        let number_properties = [
            ("streamWindow", flavour.stream_window),
            ("timeout", flavour.timeout),
            ("maxMessage", flavour.max_message),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, ts.create_number_literal(value?))));

        ts.create_object(
            health_check
                .map(|value| ("healthCheck", value))
                .into_iter()
                .chain(number_properties)
                .collect(),
        )
    }
}
