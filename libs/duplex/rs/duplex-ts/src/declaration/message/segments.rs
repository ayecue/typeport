use duplex_protocol::{MessagePlan, MessageSegment, ResponseBodyPlan};
use oxc_ast::ast::{ClassElement, TSType};
use oxc_span::SPAN;
use typedef_schema::TypeShape;
use typedef_ts::{ClassMemberModifiers, Parameter, Ts, TsTypeMapper};

use super::MessageClass;
use crate::module::imports::{STREAM_EXCHANGE, STREAM_RESPONSE, VALUE_RESPONSE};

const VALUE: &str = "value";

impl<'p, 't, 'a> MessageClass<'p, 't, 'a> {
    pub(crate) fn create_segment_type(
        ts: &Ts<'a>,
        plan: &MessagePlan<'_>,
        segment: MessageSegment,
    ) -> TSType<'a> {
        plan.find_segment(segment).map_or_else(
            || ts.create_void_type(),
            |shape| TsTypeMapper::new(ts).map_type(shape),
        )
    }

    pub(crate) fn generate_exchange(ts: &Ts<'a>, plan: &MessagePlan<'_>) -> Option<TSType<'a>> {
        let response = plan.response.as_ref()?;
        let map_segment_type = |segment| Self::create_segment_type(ts, plan, segment);
        let mut arguments = match &response.body {
            ResponseBodyPlan::Value(_) => vec![map_segment_type(MessageSegment::ResponseEnd)],
            ResponseBodyPlan::Stream(_) => vec![
                map_segment_type(MessageSegment::ResponseStart),
                map_segment_type(MessageSegment::ResponseEnd),
                map_segment_type(MessageSegment::ResponseItem),
            ],
        };

        if plan.failure().is_some() {
            arguments.push(map_segment_type(MessageSegment::Failure));
        }

        let base = match &response.body {
            ResponseBodyPlan::Value(_) => VALUE_RESPONSE,
            ResponseBodyPlan::Stream(_) => STREAM_RESPONSE,
        };
        let exchange = ts.create_type(ts.import_runtime(base), arguments);

        if plan.stream.is_none() {
            return Some(exchange);
        }

        Some(ts.create_type(
            ts.import_runtime(STREAM_EXCHANGE),
            vec![
                map_segment_type(MessageSegment::MessageEnd),
                map_segment_type(MessageSegment::MessageItem),
                exchange,
            ],
        ))
    }

    pub(super) fn generate_segment_methods(
        &self,
        segment: MessageSegment,
        shape: &TypeShape<'_>,
    ) -> [ClassElement<'a>; 2] {
        let ts = self.ts;
        let types = self.codec.types();

        self.codec.reset_locals();

        let write = self.codec.write_unspecialized_value(shape, VALUE);

        self.codec.reset_locals();

        let mut read = self.codec.read_unspecialized_value(shape, VALUE);

        read.push(ts.create_return(Some(ts.create_id(VALUE))));

        let name = segment.to_pascal();

        [
            ts.create_method(
                SPAN,
                &format!("write{name}"),
                vec![
                    self.codec.create_writer_parameter(),
                    Parameter::new(VALUE, types.map_type(shape)),
                ],
                ts.create_void_type(),
                write,
                ClassMemberModifiers::STATIC,
            ),
            ts.create_method(
                SPAN,
                &format!("read{name}"),
                vec![self.codec.create_reader_parameter()],
                types.map_type(shape),
                read,
                ClassMemberModifiers::STATIC,
            ),
        ]
    }
}
