use std::fmt;

use duplex_protocol::{
    Definition, HandshakePayloadMigration, MessageMigration, MessagePlan, MessageSegment,
    MigrationPlan, Plan, Status, Symbol,
};
use typedef_cs::{CsCode, CsMigrationBuilder, CsText};
use typedef_schema::{Direction, MinorVersionTable};

const DUPLEX_MIGRATION: &str = "global::Typeport.Duplex.Migration";
const DUPLEX_MESSAGE_TYPE: &str = "global::Typeport.Duplex.MessageType";
const DUPLEX_FRAME_KIND: &str = "global::Typeport.Duplex.FrameKind";
const DUPLEX_CHANNEL_EXCEPTION: &str = "global::Typeport.Duplex.ChannelException";

pub struct MigrationModule<'a> {
    older: MinorVersionTable<'a, Definition>,
    newer: MinorVersionTable<'a, Definition>,
    older_namespace: &'a str,
    newer_namespace: &'a str,
    source: &'a str,
    manual: bool,
}

impl<'a> MigrationModule<'a> {
    pub fn generate(
        older: MinorVersionTable<'a, Definition>,
        newer: MinorVersionTable<'a, Definition>,
        older_namespace: &'a str,
        newer_namespace: &'a str,
        source: &'a str,
        manual: bool,
    ) -> Result<Self, String> {
        let newer_latest = newer.latest();

        if newer_latest.definition.protocol().is_none() {
            return Err("declares no protocol".to_owned());
        }

        if *newer_latest.definition.status() == Status::Unavailable {
            return Err("the version is unavailable".to_owned());
        }

        let older_latest = older.latest();

        if older_latest.definition.protocol().is_none() {
            return Err("declares no protocol".to_owned());
        }

        if *older_latest.definition.status() == Status::Unavailable {
            return Err("the version is unavailable".to_owned());
        }

        let older_plan = Plan::new(older);
        let newer_plan = Plan::new(newer);
        let plan_result = if manual {
            MigrationPlan::new_manual(&older_plan, &newer_plan, newer.migration())
        } else {
            MigrationPlan::new(&older_plan, &newer_plan, newer.migration())
        };

        plan_result.map_err(|error| error.to_string())?;

        Ok(Self {
            older,
            newer,
            older_namespace,
            newer_namespace,
            source,
            manual,
        })
    }

    fn frame_kind(segment: MessageSegment) -> &'static str {
        match segment {
            MessageSegment::Message => "Message",
            MessageSegment::MessageItem => "MessageItem",
            MessageSegment::MessageEnd => "MessageEnd",
            MessageSegment::ResponseStart => "ResponseStart",
            MessageSegment::ResponseItem => "ResponseItem",
            MessageSegment::ResponseEnd => "ResponseEnd",
            MessageSegment::Failure => "Failure",
        }
    }

    fn message_type_path(newer: bool, plan: &MessagePlan<'_>) -> String {
        let alias = if newer { "NewerMajor" } else { "OlderMajor" };

        format!("{alias}.{}", plan.message.name.to_pascal_name())
    }

    fn write_message_methods(
        plan: &MigrationPlan<'_, '_>,
        conversions: &CsMigrationBuilder<'_>,
        migration: &MessageMigration<'_, '_>,
        code: &mut CsCode,
    ) {
        let message = migration.message;
        let is_from_newer = message.direction.is_from_newer();
        let method_name =
            Symbol::MigrateMethod(migration.newer_message.message, MessageSegment::Message)
                .to_pascal();
        let from_type = Self::message_type_path(is_from_newer, message.from);
        let to_type = Self::message_type_path(!is_from_newer, message.to);
        let target_alias = if is_from_newer {
            "OlderMajor"
        } else {
            "NewerMajor"
        };

        code.write_line("");
        if message.automatic {
            let source_schema = plan.types.resolve_source(message.direction);
            let target_schema = plan.types.resolve_target(message.direction);
            let from_fields = source_schema.flatten_fields(&message.from.message.fields);
            let to_rule_path = MigrationPlan::to_path(message.to);
            let to_fields = MigrationPlan::collect_fields(message.to);
            let target_partition =
                plan.types
                    .partition_target_fields(message.direction, &to_rule_path, &to_fields);
            let hook_path = migration.newer_message.message.name.as_str();
            let from_owner = message.from.message.name.to_pascal_name();
            let to_owner = message.to.message.name.to_pascal_name();
            let mut args = CsMigrationBuilder::format_manual_struct_args(
                message.direction,
                hook_path,
                &target_partition.manual_structs,
                "message",
            );

            args.extend(conversions.format_constructor_args(
                message.direction,
                &from_owner,
                &from_fields,
                (
                    &to_rule_path,
                    hook_path,
                    &to_owner,
                    &target_partition.fields,
                ),
                "message",
            ));

            args.extend(conversions.format_default_args(
                message.direction,
                &from_fields,
                (&to_rule_path, &target_partition.fields),
            ));

            code.write_block(
                format!("public virtual {to_type} {method_name}({from_type} message)"),
                |code| {
                    code.write_line(format!("return new {to_type}({});", args.join(", ")));
                },
            );

            for field in
                conversions.collect_manual_fields(message.direction, &to_rule_path, &to_fields)
            {
                let hook = CsMigrationBuilder::to_field_method_name(
                    message.direction,
                    hook_path,
                    &field.name,
                );
                let ret = conversions.format_field_type(target_alias, target_schema, field);

                code.write_line("");
                code.write_line(format!(
                    "public abstract {ret} {hook}({from_type} message);"
                ));
            }
        } else {
            code.write_line(format!(
                "public abstract {to_type} {method_name}({from_type} message);"
            ));
        }

        for (segment, rewrite) in &migration.segments {
            let rewrite = *rewrite;
            let seg_method =
                Symbol::MigrateMethod(migration.newer_message.message, *segment).to_pascal();
            let from_alias = if rewrite.direction.is_from_newer() {
                "NewerMajor"
            } else {
                "OlderMajor"
            };
            let to_alias = if rewrite.direction.is_from_newer() {
                "OlderMajor"
            } else {
                "NewerMajor"
            };
            let from_ty = conversions.format_shape(from_alias, rewrite.from);
            let to_ty = conversions.format_shape(to_alias, rewrite.to);

            code.write_line("");

            if rewrite.automatic {
                let expr =
                    conversions.convert(rewrite.direction, rewrite.from, rewrite.to, "value");

                code.write_block(
                    format!("public virtual {to_ty} {seg_method}({from_ty} value)"),
                    |code| {
                        code.write_line(format!("return {expr};"));
                    },
                );
            } else {
                code.write_line(format!(
                    "public abstract {to_ty} {seg_method}({from_ty} value);"
                ));
            }
        }
    }

    fn write_handshake_methods(
        plan: &MigrationPlan<'_, '_>,
        conversions: &CsMigrationBuilder<'_>,
        code: &mut CsCode,
    ) {
        for (base_method, convert_method, payload) in [
            ("MigrateOpen", "ConvertOpen", &plan.handshake.open),
            ("MigrateAck", "ConvertAck", &plan.handshake.ack),
            ("MigrateRefusal", "ConvertRefusal", &plan.handshake.refusal),
        ] {
            if !payload.requires_migration() {
                continue;
            }

            Self::write_handshake_payload_method(
                base_method,
                convert_method,
                payload,
                conversions,
                code,
            );
        }
    }

    fn write_handshake_payload_method(
        base_method: &str,
        convert_method: &str,
        payload: &HandshakePayloadMigration<'_, '_>,
        conversions: &CsMigrationBuilder<'_>,
        code: &mut CsCode,
    ) {
        let is_from_newer = payload.direction.is_from_newer();
        let (from_shape, to_shape) = if is_from_newer {
            (payload.newer, payload.older)
        } else {
            (payload.older, payload.newer)
        };
        let from_alias = if is_from_newer {
            "NewerMajor"
        } else {
            "OlderMajor"
        };
        let to_alias = if is_from_newer {
            "OlderMajor"
        } else {
            "NewerMajor"
        };

        code.write_line("");

        match (from_shape, to_shape) {
            (Some(from_s), Some(to_s)) => {
                let from_ty = conversions.format_shape(from_alias, from_s);
                let to_ty = conversions.format_shape(to_alias, to_s);

                if payload.automatic {
                    let expr = conversions.convert(payload.direction, from_s, to_s, "value");

                    code.write_block(
                        format!("public virtual {to_ty} {convert_method}({from_ty} value)"),
                        |code| {
                            code.write_line(format!("return {expr};"));
                        },
                    );
                } else {
                    code.write_line(format!(
                        "public abstract {to_ty} {convert_method}({from_ty} value);"
                    ));
                }

                code.write_line("");
                code.write_line(format!(
                    "public override object? {base_method}(object? value) => {convert_method}(({from_ty})value!);"
                ));
            }
            (Some(from_s), None) => {
                let from_ty = conversions.format_shape(from_alias, from_s);

                code.write_line(format!(
                    "public abstract void {convert_method}({from_ty} value);"
                ));
                code.write_line("");
                code.write_block(
                    format!("public override object? {base_method}(object? value)"),
                    |code| {
                        code.write_line(format!("{convert_method}(({from_ty})value!);"));
                        code.write_line("return null;");
                    },
                );
            }
            (None, Some(to_s)) => {
                let to_ty = conversions.format_shape(to_alias, to_s);

                code.write_line(format!("public abstract {to_ty} {convert_method}();"));
                code.write_line("");
                code.write_line(format!(
                    "public override object? {base_method}(object? value) => {convert_method}();"
                ));
            }
            (None, None) => unreachable!("requires_migration excludes (None, None)"),
        }
    }

    fn write_type_lookups(plan: &MigrationPlan<'_, '_>, code: &mut CsCode) {
        code.write_line("");
        code.write_block(
            format!(
                "public override {DUPLEX_MESSAGE_TYPE}? GetOlderType({DUPLEX_MESSAGE_TYPE} type)"
            ),
            |code| {
                for migration in &plan.messages {
                    let newer = Self::message_type_path(true, migration.newer_message);
                    let older = Self::message_type_path(false, migration.older_message);

                    code.write_line(format!(
                        "if (type == {newer}.MessageType) return {older}.MessageType;"
                    ));
                }

                code.write_line("return null;");
            },
        );

        code.write_line("");
        code.write_block(
            format!(
                "public override {DUPLEX_MESSAGE_TYPE}? GetNewerType({DUPLEX_MESSAGE_TYPE} type)"
            ),
            |code| {
                for migration in &plan.messages {
                    let older = Self::message_type_path(false, migration.older_message);
                    let newer = Self::message_type_path(true, migration.newer_message);

                    code.write_line(format!(
                        "if (type == {older}.MessageType) return {newer}.MessageType;"
                    ));
                }

                code.write_line("return null;");
            },
        );
    }

    fn write_rewrite(
        plan: &MigrationPlan<'_, '_>,
        conversions: &CsMigrationBuilder<'_>,
        code: &mut CsCode,
    ) {
        code.write_line("");
        code.write_block(
            format!(
                "public override object? Rewrite({DUPLEX_FRAME_KIND} segment, {DUPLEX_MESSAGE_TYPE} type, object? value)"
            ),
            |code| {
                for migration in &plan.messages {
                    let message = migration.message;
                    let segments =
                        std::iter::once((MessageSegment::Message, message.direction, None)).chain(
                            migration.segments.iter().map(|(segment, rewrite)| {
                                (*segment, rewrite.direction, Some(rewrite.from))
                            }),
                        );

                    for (segment, direction, from_shape) in segments {
                        let is_from_newer = direction.is_from_newer();
                        let msg_plan = if is_from_newer {
                            migration.newer_message
                        } else {
                            migration.older_message
                        };
                        let msg_type = Self::message_type_path(is_from_newer, msg_plan);
                        let method =
                            Symbol::MigrateMethod(migration.newer_message.message, segment)
                                .to_pascal();
                        let cast_type = match from_shape {
                            None => Self::message_type_path(is_from_newer, message.from),
                            Some(shape) => {
                                let alias = if is_from_newer {
                                    "NewerMajor"
                                } else {
                                    "OlderMajor"
                                };

                                conversions.format_shape(alias, shape)
                            }
                        };
                        let frame_kind = Self::frame_kind(segment);

                        code.write_line(format!(
                            "if (type == {msg_type}.MessageType && segment == {DUPLEX_FRAME_KIND}.{frame_kind}) return {method}(({cast_type})value!);"
                        ));
                    }
                }

                for migration in &plan.messages {
                    for &segment in &migration.passthrough_segments {
                        let is_up =
                            (migration.message.direction == Direction::Up) != segment.is_response();
                        let msg_plan = if is_up {
                            migration.older_message
                        } else {
                            migration.newer_message
                        };
                        let msg_type = Self::message_type_path(!is_up, msg_plan);
                        let frame_kind = Self::frame_kind(segment);

                        code.write_line(format!(
                            "if (type == {msg_type}.MessageType && segment == {DUPLEX_FRAME_KIND}.{frame_kind}) return value;"
                        ));
                    }
                }

                code.write_line(format!(
                    "throw {DUPLEX_CHANNEL_EXCEPTION}.CreateUnavailable();"
                ));
            },
        );
    }
}

impl fmt::Display for MigrationModule<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let older_plan = Plan::new(self.older);
        let newer_plan = Plan::new(self.newer);
        let plan = if self.manual {
            MigrationPlan::new_manual(&older_plan, &newer_plan, self.newer.migration())
        } else {
            MigrationPlan::new(&older_plan, &newer_plan, self.newer.migration())
        }
        .expect("MigrationModule::generate validated the migration plan");
        let conversions = CsMigrationBuilder::new(&plan.types, "OlderMajor", "NewerMajor");
        let older_protocol = plan.older_protocol.protocol.name.to_pascal_name();
        let newer_protocol = plan.newer_protocol.protocol.name.to_pascal_name();
        let class_name = Symbol::Migration(
            plan.newer_protocol.protocol,
            plan.older_protocol.version.major,
        )
        .to_pascal();

        let mut code = CsCode::default();

        code.write_line(format!(
            "// Generated by typeport from {}; do not edit.",
            self.source
        ));
        code.write_line("#nullable enable");
        code.write_line("");
        code.write_line(format!(
            "using OlderMajor = global::{}.Provider;",
            self.older_namespace
        ));
        code.write_line(format!(
            "using NewerMajor = global::{}.Provider;",
            self.newer_namespace
        ));
        code.write_line("");
        code.write_versioned_runtime_markers(
            &["Typeport.Typedef.Core", "Typeport.Duplex"],
            |namespace| {
                if namespace == "Typeport.Duplex" {
                    "GENERATED_CODE_1_0"
                } else {
                    typedef_schema::GENERATED_CODE_MARKER
                }
            },
        );
        code.write_line("[assembly: global::Typeport.Duplex.GeneratedProviderCode_1_0]");
        code.write_line("");
        code.write_line(format!("namespace {}.Provider;", self.newer_namespace));
        code.write_line("");

        code.write_block(
            format!("public abstract class {class_name} : {DUPLEX_MIGRATION}"),
            |code| {
                code.write_line(format!(
                    "protected {class_name}() : base(OlderMajor.{older_protocol}.Binding, NewerMajor.{newer_protocol}.Binding) {{ }}"
                ));

                for migration in &plan.messages {
                    Self::write_message_methods(&plan, &conversions, migration, code);
                }

                Self::write_handshake_methods(&plan, &conversions, code);
                Self::write_type_lookups(&plan, code);
                Self::write_rewrite(&plan, &conversions, code);

                for conversion in &plan.resolve_conversions() {
                    code.write_line("");
                    conversions.write_conversion_methods(code, conversion);
                }
            },
        );

        formatter.write_str(&code.into_text())
    }
}
