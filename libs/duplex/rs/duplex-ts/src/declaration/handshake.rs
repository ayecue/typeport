use duplex_protocol::{ProtocolPlan, Role, Symbol};
use oxc_ast::ast::{ClassElement, Statement, TSType};
use oxc_span::SPAN;
use typecast_binary_layout_ts::BinaryStatementBuilder;
use typedef_schema::TypeShape;
use typedef_ts::{ClassMemberModifiers, Parameter, Ts};

use crate::module::imports::HANDSHAKE_PAYLOAD_DESCRIPTOR;

const UNUSED_WRITER: &str = "_writer";
const UNUSED_READER: &str = "_reader";

pub(crate) struct HandshakeClass<'p, 't, 'a> {
    ts: &'t Ts<'a>,
    codec: &'t BinaryStatementBuilder<'t, 'a>,
    plan: &'p ProtocolPlan<'p>,
}

impl<'p, 't, 'a> HandshakeClass<'p, 't, 'a> {
    pub(crate) fn new(
        ts: &'t Ts<'a>,
        codec: &'t BinaryStatementBuilder<'t, 'a>,
        plan: &'p ProtocolPlan<'p>,
    ) -> Self {
        Self { ts, codec, plan }
    }

    fn create_payload_type(&self, payload: Option<&TypeShape<'_>>) -> TSType<'a> {
        payload.map_or_else(
            || self.ts.create_undefined_type(),
            |payload| self.codec.types().map_type(payload),
        )
    }

    fn create_payload_descriptor(&self) -> ClassElement<'a> {
        let ts = self.ts;
        let types = [&self.plan.open, &self.plan.ack, &self.plan.refusal]
            .into_iter()
            .map(|payload| self.create_payload_type(payload.as_ref()))
            .collect();
        let ClassElement::PropertyDefinition(mut property) = ts.create_property(
            SPAN,
            "payloads",
            Some(ts.create_type(ts.import_runtime(HANDSHAKE_PAYLOAD_DESCRIPTOR), types)),
            None,
            ClassMemberModifiers::STATIC_READONLY,
        ) else {
            unreachable!()
        };

        property.declare = true;
        property.optional = true;

        ClassElement::PropertyDefinition(property)
    }

    pub(crate) fn generate_declaration(&self, role: Role) -> Statement<'a> {
        let ts = self.ts;
        let protocol = self.plan.protocol;
        let mut elements = vec![
            ts.create_property(
                SPAN,
                "hasOpen",
                None,
                Some(ts.create_boolean_literal(self.plan.open.is_some())),
                ClassMemberModifiers::STATIC_READONLY,
            ),
            self.create_payload_descriptor(),
        ];

        for (sender, name, value, placeholder, payload) in [
            (Role::Client, "Open", "open", "_open", &self.plan.open),
            (Role::Provider, "Ack", "ack", "_ack", &self.plan.ack),
            (
                Role::Provider,
                "Refusal",
                "refusal",
                "_refusal",
                &self.plan.refusal,
            ),
        ] {
            self.codec.reset_locals();
            elements.push(if role == sender {
                self.generate_writer(name, value, placeholder, payload.as_ref())
            } else {
                self.generate_reader(name, value, payload.as_ref())
            });
        }

        ts.create_class(
            SPAN,
            &Symbol::Handshake(protocol).to_pascal(),
            false,
            None,
            elements,
        )
    }

    fn generate_writer(
        &self,
        name: &str,
        value: &'static str,
        placeholder: &'static str,
        payload: Option<&TypeShape<'_>>,
    ) -> ClassElement<'a> {
        let ts = self.ts;
        let writer = self.codec.create_writer_parameter();
        let (writer, parameter, statements) = match payload {
            Some(payload) => (
                writer,
                value,
                self.codec.write_unspecialized_value(payload, value),
            ),
            None => (
                Parameter::new(UNUSED_WRITER, writer.ty),
                placeholder,
                Vec::new(),
            ),
        };

        ts.create_method(
            SPAN,
            &format!("write{name}"),
            vec![
                writer,
                Parameter::new(parameter, self.create_payload_type(payload)),
            ],
            ts.create_void_type(),
            statements,
            ClassMemberModifiers::STATIC,
        )
    }

    fn generate_reader(
        &self,
        name: &str,
        value: &'static str,
        payload: Option<&TypeShape<'_>>,
    ) -> ClassElement<'a> {
        let ts = self.ts;
        let reader = self.codec.create_reader_parameter();
        let (reader, statements) = match payload {
            Some(payload) => {
                let mut statements = self.codec.read_unspecialized_value(payload, value);

                statements.push(ts.create_return(Some(ts.create_id(value))));

                (reader, statements)
            }
            None => (
                Parameter::new(UNUSED_READER, reader.ty),
                vec![ts.create_return(Some(ts.create_undefined_literal()))],
            ),
        };

        ts.create_method(
            SPAN,
            &format!("read{name}"),
            vec![reader],
            self.create_payload_type(payload),
            statements,
            ClassMemberModifiers::STATIC,
        )
    }
}
