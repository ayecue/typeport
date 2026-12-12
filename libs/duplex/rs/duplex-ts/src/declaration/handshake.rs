use duplex_protocol::{ProtocolPlan, Symbol};
use oxc_ast::ast::{ClassElement, Statement, TSType};
use oxc_span::SPAN;
use typecast_binary_ts::{READER_TYPE, WRITER_TYPE};
use typedef_schema::TypeShape;

const UNUSED_WRITER: &str = "_writer";
const UNUSED_READER: &str = "_reader";

use typecast_binary_layout_ts::BinaryStatementBuilder;
use typedef_ts::{ClassMemberModifiers, Parameter, Ts, TsTypeMapper};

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

    pub(crate) fn generate_payload(ts: &Ts<'a>, payload: Option<&TypeShape<'_>>) -> TSType<'a> {
        payload.map_or_else(
            || ts.create_undefined_type(),
            |payload| TsTypeMapper::new(ts).map_type(payload),
        )
    }

    pub(crate) fn generate_declaration(&self) -> Statement<'a> {
        let ts = self.ts;
        let protocol = self.plan.protocol;
        let mut elements = Vec::new();

        for (name, value, placeholder, payload) in [
            ("Open", "open", "_open", &self.plan.open),
            ("Ack", "ack", "_ack", &self.plan.ack),
            ("Refusal", "refusal", "_refusal", &self.plan.refusal),
        ] {
            elements.extend(self.generate_methods(name, [value, placeholder], payload.as_ref()));
        }

        ts.create_class(
            SPAN,
            &Symbol::Handshake(protocol).to_pascal(),
            false,
            None,
            elements,
        )
    }

    fn generate_methods(
        &self,
        name: &str,
        [value, placeholder]: [&'static str; 2],
        payload: Option<&TypeShape<'_>>,
    ) -> [ClassElement<'a>; 2] {
        let ts = self.ts;
        let create_payload_type = || Self::generate_payload(ts, payload);
        let (write_statements, read_statements, writer, reader, parameter) = match payload {
            Some(payload) => {
                self.codec.reset_locals();

                let write_statements = self.codec.write_value(payload, value);

                self.codec.reset_locals();

                let mut read_statements = self.codec.read_value(payload, value);

                read_statements.push(ts.create_return(Some(ts.create_id(value))));

                (
                    write_statements,
                    read_statements,
                    self.codec.create_writer_parameter(),
                    self.codec.create_reader_parameter(),
                    value,
                )
            }
            None => (
                Vec::new(),
                vec![ts.create_return(Some(ts.create_undefined_literal()))],
                Parameter::new(UNUSED_WRITER, ts.create_type(WRITER_TYPE, Vec::new())),
                Parameter::new(UNUSED_READER, ts.create_type(READER_TYPE, Vec::new())),
                placeholder,
            ),
        };

        [
            ts.create_method(
                SPAN,
                &format!("write{name}"),
                vec![writer, Parameter::new(parameter, create_payload_type())],
                ts.create_void_type(),
                write_statements,
                ClassMemberModifiers::STATIC,
            ),
            ts.create_method(
                SPAN,
                &format!("read{name}"),
                vec![reader],
                create_payload_type(),
                read_statements,
                ClassMemberModifiers::STATIC,
            ),
        ]
    }
}
