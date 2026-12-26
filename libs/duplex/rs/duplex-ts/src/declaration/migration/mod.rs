use duplex_protocol::{MessageMigration, MessagePlan, MessageSegment, MigrationPlan, Symbol};
use oxc_ast::ast::{BinaryOperator, ClassElement, Statement};
use oxc_span::SPAN;
use typedef_schema::Direction;
use typedef_ts::{ClassMemberModifiers, Parameter, Ts, TsMigrationBuilder, TsTypeMapper};

use crate::declaration::UNAVAILABLE_METHOD;
use crate::module::imports::{CHANNEL_ERROR, IMESSAGE, MESSAGE_SEGMENT, MIGRATION};

pub(crate) const OLDER: &str = "older";
pub(crate) const NEWER: &str = "newer";
const SEGMENT: &str = "segment";
const MESSAGE: &str = "message";
const UNUSED_MESSAGE: &str = "_message";
const VALUE: &str = "value";
const TYPE: &str = "type";

pub(crate) struct MigrationClass<'p, 't, 'a> {
    ts: &'t Ts<'a>,
    plan: &'p MigrationPlan<'p, 'p>,
    name: String,
}

impl<'p, 't, 'a> MigrationClass<'p, 't, 'a> {
    pub(crate) fn new(ts: &'t Ts<'a>, plan: &'p MigrationPlan<'p, 'p>) -> Self {
        let name = Symbol::Migration(
            plan.newer_protocol.protocol,
            plan.older_protocol.version.major,
        )
        .to_pascal();

        Self { ts, plan, name }
    }

    pub(crate) fn generate_declaration(&self) -> Statement<'a> {
        let ts = self.ts;
        let older_protocol = &self.plan.older_protocol.protocol.name;
        let newer_protocol = &self.plan.newer_protocol.protocol.name;
        let mut elements = vec![ts.create_constructor(
            Vec::new(),
            vec![ts.create_expression_statement(ts.create_call(
                ts.create_super(),
                vec![
                    ts.create_path(&format!("{OLDER}.{older_protocol}")),
                    ts.create_path(&format!("{NEWER}.{newer_protocol}")),
                ],
            ))],
        )];

        for migration in &self.plan.messages {
            elements.extend(self.generate_methods(migration));
        }

        elements.extend([
            self.create_type_reference(true),
            self.create_type_reference(false),
            self.rewrite(),
        ]);
        elements.extend(
            self.create_conversions()
                .generate_methods(&self.plan.resolve_conversions()),
        );

        ts.create_class(
            SPAN,
            &self.name,
            true,
            Some((
                ts.create_id(ts.import_runtime(MIGRATION)),
                vec![
                    ts.create_typeof(&format!("{OLDER}.{older_protocol}")),
                    ts.create_typeof(&format!("{NEWER}.{newer_protocol}")),
                ],
            )),
            elements,
        )
    }

    fn create_conversions(&self) -> TsMigrationBuilder<'_, 'a> {
        TsMigrationBuilder::new(self.ts, &self.plan.types, OLDER, NEWER)
    }

    fn generate_types(&self, newer: bool) -> TsTypeMapper<'t, 'a> {
        TsTypeMapper::new(self.ts).with_namespace(if newer { NEWER } else { OLDER })
    }

    fn create_message_path(newer: bool, plan: &MessagePlan<'_>) -> String {
        format!(
            "{}.{}",
            if newer { NEWER } else { OLDER },
            plan.message.name
        )
    }

    fn generate_methods(&self, migration: &MessageMigration<'_, '_>) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let message = migration.message;
        let is_from_newer = message.direction.is_from_newer();
        let name = Symbol::MigrateMethod(migration.newer_message.message, MessageSegment::Message)
            .name()
            .to_camel();
        let from_type = ts.create_type(
            &Self::create_message_path(is_from_newer, message.from),
            Vec::new(),
        );
        let to_path = Self::create_message_path(!is_from_newer, message.to);
        let conversions = self.create_conversions();
        let mut methods = vec![if message.automatic {
            let target_fields = MigrationPlan::collect_fields(message.to);
            let properties = conversions.convert_properties(
                message.direction,
                &MigrationPlan::collect_fields(message.from),
                (&MigrationPlan::to_path(message.to), &target_fields),
                MESSAGE,
            );
            let parameter = if message.from.message.fields.is_empty() {
                UNUSED_MESSAGE
            } else {
                MESSAGE
            };
            ts.create_method(
                SPAN,
                &name,
                vec![Parameter::new(parameter, from_type)],
                ts.create_type(&to_path, Vec::new()),
                vec![ts.create_return(Some(conversions.construct(
                    &to_path,
                    !target_fields.is_empty(),
                    properties,
                )))],
                ClassMemberModifiers::NONE,
            )
        } else {
            ts.create_abstract_method(
                &name,
                vec![Parameter::new(MESSAGE, from_type)],
                ts.create_type(&to_path, Vec::new()),
            )
        }];

        for (segment, rewrite) in &migration.segments {
            let rewrite = *rewrite;
            let name = Symbol::MigrateMethod(migration.newer_message.message, *segment)
                .name()
                .to_camel();
            let from_type = self
                .generate_types(rewrite.direction.is_from_newer())
                .map_type(rewrite.from);
            let to_type = self
                .generate_types(!rewrite.direction.is_from_newer())
                .map_type(rewrite.to);

            methods.push(if rewrite.automatic {
                ts.create_method(
                    SPAN,
                    &name,
                    vec![Parameter::new(VALUE, from_type)],
                    to_type,
                    vec![ts.create_return(Some(conversions.convert(
                        rewrite.direction,
                        rewrite.from,
                        rewrite.to,
                        &|| ts.create_id(VALUE),
                    )))],
                    ClassMemberModifiers::NONE,
                )
            } else {
                ts.create_abstract_method(&name, vec![Parameter::new(VALUE, from_type)], to_type)
            });
        }

        methods
    }

    fn create_type_reference(&self, is_older: bool) -> ClassElement<'a> {
        let ts = self.ts;
        let mut body: Vec<Statement<'a>> = self
            .plan
            .messages
            .iter()
            .map(|migration| {
                let (from_path, to_path) = if is_older {
                    (
                        Self::create_message_path(true, migration.newer_message),
                        Self::create_message_path(false, migration.older_message),
                    )
                } else {
                    (
                        Self::create_message_path(false, migration.older_message),
                        Self::create_message_path(true, migration.newer_message),
                    )
                };

                ts.create_if(
                    ts.create_binary(
                        ts.create_id(TYPE),
                        BinaryOperator::StrictEquality,
                        ts.create_path(&from_path),
                    ),
                    vec![ts.create_return(Some(ts.create_path(&to_path)))],
                    None,
                )
            })
            .collect();

        body.push(ts.create_return(Some(ts.create_undefined_literal())));

        ts.create_method(
            SPAN,
            if is_older {
                "getOlderType"
            } else {
                "getNewerType"
            },
            vec![Parameter::new(
                TYPE,
                ts.create_type(ts.import_runtime(IMESSAGE), Vec::new()),
            )],
            ts.create_union_type(vec![
                ts.create_type(ts.import_runtime(IMESSAGE), Vec::new()),
                ts.create_undefined_type(),
            ]),
            body,
            ClassMemberModifiers::OVERRIDE,
        )
    }

    fn rewrite(&self) -> ClassElement<'a> {
        let ts = self.ts;
        let segment_type = ts.import_runtime(MESSAGE_SEGMENT);
        let mut body: Vec<Statement<'a>> = Vec::new();

        for migration in &self.plan.messages {
            let message = migration.message;
            let segments = std::iter::once((MessageSegment::Message, message.direction, None))
                .chain(
                    migration.segments.iter().map(|(segment, rewrite)| {
                        (*segment, rewrite.direction, Some(rewrite.from))
                    }),
                );

            for (segment, direction, from_shape) in segments {
                let is_from_newer = direction.is_from_newer();
                let message_plan = if is_from_newer {
                    migration.newer_message
                } else {
                    migration.older_message
                };
                let from_type = match from_shape {
                    None => ts.create_type(
                        &Self::create_message_path(is_from_newer, message.from),
                        Vec::new(),
                    ),
                    Some(from_shape) => self.generate_types(is_from_newer).map_type(from_shape),
                };
                let condition = ts.create_and(
                    ts.create_binary(
                        ts.create_id(TYPE),
                        BinaryOperator::StrictEquality,
                        ts.create_path(&Self::create_message_path(is_from_newer, message_plan)),
                    ),
                    ts.create_binary(
                        ts.create_id(SEGMENT),
                        BinaryOperator::StrictEquality,
                        ts.create_member(ts.create_id(segment_type), segment.to_pascal()),
                    ),
                );

                body.push(ts.create_if(
                    condition,
                    vec![
                            ts.create_return(Some(
                                ts.create_method_call(
                                    ts.create_this(),
                                    &Symbol::MigrateMethod(
                                        migration.newer_message.message,
                                        segment,
                                    )
                                    .name()
                                    .to_camel(),
                                    vec![ts.create_as(ts.create_id(VALUE), from_type)],
                                ),
                            )),
                        ],
                    None,
                ));
            }
        }

        for migration in &self.plan.messages {
            for &segment in &migration.passthrough_segments {
                let is_up = (migration.message.direction == Direction::Up) != segment.is_response();
                let message_plan = if is_up {
                    migration.older_message
                } else {
                    migration.newer_message
                };
                let condition = ts.create_and(
                    ts.create_binary(
                        ts.create_id(TYPE),
                        BinaryOperator::StrictEquality,
                        ts.create_path(&Self::create_message_path(!is_up, message_plan)),
                    ),
                    ts.create_binary(
                        ts.create_id(SEGMENT),
                        BinaryOperator::StrictEquality,
                        ts.create_member(ts.create_id(segment_type), segment.to_pascal()),
                    ),
                );

                body.push(ts.create_if(
                    condition,
                    vec![ts.create_return(Some(ts.create_id(VALUE)))],
                    None,
                ));
            }
        }

        body.push(ts.create_throw(ts.create_method_call(
            ts.create_id(ts.import_runtime(CHANNEL_ERROR)),
            UNAVAILABLE_METHOD,
            Vec::new(),
        )));

        ts.create_method(
            SPAN,
            "rewrite",
            vec![
                Parameter::new(SEGMENT, ts.create_type(segment_type, Vec::new())),
                Parameter::new(
                    TYPE,
                    ts.create_type(ts.import_runtime(IMESSAGE), Vec::new()),
                ),
                Parameter::new(VALUE, ts.create_unknown_type()),
            ],
            ts.create_unknown_type(),
            body,
            ClassMemberModifiers::OVERRIDE,
        )
    }
}
