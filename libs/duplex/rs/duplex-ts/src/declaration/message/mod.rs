mod segments;

use duplex_protocol::{MessagePlan, MessageSegment, Protocol, ProtocolPlan, Symbol};
use oxc_ast::ast::{ClassElement, Statement};
use oxc_span::SPAN;
use typecast_binary_layout_ts::{BinaryMemberBuilder, BinaryStatementBuilder};
use typedef_ts::{ClassMemberModifiers, Parameter, Ts, TsFieldMemberBuilder, TsMetadata, TsName};

use crate::module::imports::MESSAGE;

const OBJECT: &str = "object";

pub(crate) struct MessageClass<'p, 't, 'a> {
    ts: &'t Ts<'a>,
    codec: &'t BinaryStatementBuilder<'t, 'a>,
    protocol: &'p ProtocolPlan<'p>,
    plan: &'p MessagePlan<'p>,
}

impl<'p, 't, 'a> MessageClass<'p, 't, 'a> {
    pub(crate) fn new(
        ts: &'t Ts<'a>,
        codec: &'t BinaryStatementBuilder<'t, 'a>,
        protocol: &'p ProtocolPlan<'p>,
        plan: &'p MessagePlan<'p>,
    ) -> Self {
        Self {
            ts,
            codec,
            protocol,
            plan,
        }
    }

    fn format_sender_path(&self) -> String {
        format!(
            "{}.{}",
            Symbol::Peers(self.protocol.protocol).to_pascal(),
            self.plan.sender.name
        )
    }

    fn generate_flags(&self) -> Vec<ClassElement<'a>> {
        let ts = self.ts;

        [
            ("hasResponse", self.plan.has_response()),
            ("hasMessageStream", self.plan.stream.is_some()),
            ("hasResponseStream", self.plan.response_stream().is_some()),
            (
                "hasResponseStart",
                self.plan
                    .response_stream()
                    .is_some_and(|stream| stream.start.is_some()),
            ),
        ]
        .into_iter()
        .filter(|(_, is_set)| *is_set)
        .map(|(name, _)| {
            ts.create_property(
                SPAN,
                name,
                None,
                Some(ts.create_boolean_literal(true)),
                ClassMemberModifiers::STATIC_READONLY.with_override(true),
            )
        })
        .collect()
    }

    pub(crate) fn generate_declaration(&self) -> Vec<Statement<'a>> {
        let ts = self.ts;
        let message = self.plan.message;
        let name = &message.name;
        let types = self.codec.types();
        let schema = self.codec.layout().schema();
        let members = TsFieldMemberBuilder::new(types, schema, &message.fields, name.clone());
        let binary = BinaryMemberBuilder::new(self.codec, &self.plan.body, name.clone());
        let fields = if members.has_properties() {
            ts.create_type(&members.format_fields_type(), Vec::new())
        } else {
            ts.create_type(OBJECT, Vec::new())
        };
        let sender = self.format_sender_path();
        let mut arguments = vec![ts.create_type(&sender, Vec::new()), fields];

        arguments.extend(Self::generate_exchange(ts, self.plan));

        let constructor = if members.has_properties() {
            ts.create_constructor(
                vec![Parameter::new(
                    "body",
                    ts.create_type(&members.format_fields_type(), Vec::new()),
                )],
                vec![ts.create_expression_statement(
                    ts.create_call(ts.create_super(), vec![ts.create_id("body")]),
                )],
            )
        } else {
            ts.create_constructor(
                Vec::new(),
                vec![ts.create_expression_statement(
                    ts.create_call(ts.create_super(), vec![ts.create_object(Vec::new())]),
                )],
            )
        };
        let mut elements = vec![
            ts.create_property(
                SPAN,
                "id",
                None,
                Some(ts.create_number_literal(self.plan.id)),
                ClassMemberModifiers::STATIC_READONLY,
            ),
            ts.create_property(
                SPAN,
                "since",
                None,
                Some(ts.create_number_literal(self.plan.added_minor)),
                ClassMemberModifiers::STATIC_READONLY,
            ),
            ts.create_property(
                SPAN,
                "sender",
                None,
                Some(ts.create_path(&sender)),
                ClassMemberModifiers::STATIC_READONLY,
            ),
            constructor,
        ];

        if let Some(key) = message.snapshot_key() {
            let value = ts.create_member(ts.create_id("message"), &key.name.to_property_name());

            elements.push(ts.create_method(
                SPAN,
                "getSnapshotKey",
                vec![Parameter::new("message", ts.create_type(name, Vec::new()))],
                ts.create_number_type(),
                vec![ts.create_return(Some(value))],
                ClassMemberModifiers::STATIC,
            ));
        }

        if let Some(timeout) = message.timeout {
            elements.push(ts.create_property(
                SPAN,
                "timeout",
                None,
                Some(ts.create_number_literal(timeout)),
                ClassMemberModifiers::STATIC_READONLY,
            ));
        }

        if self.plan.limit != Protocol::DEFAULT_LIMIT {
            elements.push(ts.create_property(
                SPAN,
                "limit",
                None,
                Some(ts.create_number_literal(self.plan.limit)),
                ClassMemberModifiers::STATIC_READONLY.with_override(true),
            ));
        }

        let response_stream = self.plan.response_stream();

        for (name, stream) in [
            ("messageItemRange", self.plan.stream.as_ref()),
            ("responseItemRange", response_stream),
        ] {
            let Some(stream) = stream.filter(|stream| !stream.items.is_any()) else {
                continue;
            };
            let max = stream.items.max.map_or_else(
                || ts.create_global("Infinity"),
                |max| ts.create_number_literal(max),
            );

            elements.push(ts.create_property(
                SPAN,
                name,
                None,
                Some(ts.create_as_const(
                    ts.create_array_literal(vec![ts.create_number_literal(stream.items.min), max]),
                )),
                ClassMemberModifiers::STATIC_READONLY.with_override(true),
            ));
        }

        for (name, stream) in [
            ("messageItemSize", self.plan.stream.as_ref()),
            ("responseItemSize", response_stream),
        ] {
            let Some(size) = stream.and_then(|stream| stream.item_size) else {
                continue;
            };

            elements.push(ts.create_property(
                SPAN,
                name,
                None,
                Some(ts.create_number_literal(size)),
                ClassMemberModifiers::STATIC_READONLY.with_override(true),
            ));
        }

        let metadata = TsMetadata::new(types, schema);

        elements.extend(metadata.generate_static_members(
            &message.docs,
            &message.tags,
            metadata.generate_field_metadata(members.properties()),
            true,
        ));
        elements.extend(members.generate_getters());
        elements.push(binary.generate_write(false, Vec::new()));
        elements.push(binary.generate_read());
        elements.extend(self.generate_flags());
        for segment in MessageSegment::ALL {
            if let Some(shape) = self.plan.find_segment(segment) {
                elements.extend(self.generate_segment_methods(segment, shape));
            }
        }

        let mut statements = vec![ts.create_class(
            ts.attach_docs(&message.docs),
            name,
            false,
            Some((ts.create_id(ts.import_runtime(MESSAGE)), arguments)),
            elements,
        )];
        let interfaces = members.generate_interfaces();

        if !interfaces.is_empty() {
            statements.push(ts.create_namespace(name, interfaces));
        }

        statements
    }
}
