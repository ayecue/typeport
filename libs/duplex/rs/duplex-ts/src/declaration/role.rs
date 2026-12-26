use duplex_protocol::{MessagePlan, MessageSegment, Role, RolePlan, Symbol};
use oxc_ast::ast::{Statement, TSType};
use oxc_span::SPAN;
use typedef_ts::{ClassMemberModifiers, Parameter, RuntimeSymbol, Ts, TypeParameter};

use super::message::MessageClass;
use crate::module::imports::{
    CLIENT_CHANNEL, CLIENT_OPTIONS, INBOUND, INCOMING_STREAM, NEXT, PROVIDER_CHANNEL,
    PROVIDER_OPTIONS, REPLY, RESPONSE_WRITER, ROUTE_CONTEXT, ROUTE_RESULT, ROUTER, TRANSPORT,
};

const ROUTED_MESSAGE: &str = "M";
const PROMISE: &str = "Promise";

pub(crate) struct RoleDeclarationBuilder<'p, 't, 'a> {
    ts: &'t Ts<'a>,
    plan: RolePlan<'p, 'p>,
}

impl<'p, 't, 'a> RoleDeclarationBuilder<'p, 't, 'a> {
    pub(crate) fn new(ts: &'t Ts<'a>, plan: RolePlan<'p, 'p>) -> Self {
        Self { ts, plan }
    }

    pub(crate) fn generate_declarations(&self) -> Vec<Statement<'a>> {
        let router = Self::has_router(self.plan).then(|| self.generate_router());

        router
            .into_iter()
            .chain([self.generate_channel()])
            .collect()
    }

    pub(crate) fn has_router(plan: RolePlan<'_, '_>) -> bool {
        plan.collect_inbound_messages().next().is_some()
    }

    fn format_peer_path(&self) -> String {
        format!(
            "{}.{}",
            Symbol::Peers(self.plan.protocol()).to_pascal(),
            self.plan.local_peer().name
        )
    }

    fn create_peer_arguments(&self) -> Vec<TSType<'a>> {
        vec![
            self.ts.create_typeof(&self.plan.protocol().name),
            self.ts.create_type(&self.format_peer_path(), Vec::new()),
        ]
    }

    fn create_base(
        &self,
        base: RuntimeSymbol,
    ) -> (oxc_ast::ast::Expression<'a>, Vec<oxc_ast::ast::TSType<'a>>) {
        (
            self.ts.create_id(self.ts.import_runtime(base)),
            self.create_peer_arguments(),
        )
    }

    fn create_output_type(ts: &Ts<'a>, message: &MessagePlan<'_>) -> TSType<'a> {
        MessageClass::create_segment_type(ts, message, MessageSegment::ResponseEnd)
    }

    fn create_items_type(&self, message: &MessagePlan<'_>) -> TSType<'a> {
        self.ts.create_type(
            self.ts.import_runtime(INCOMING_STREAM),
            vec![
                MessageClass::create_segment_type(self.ts, message, MessageSegment::MessageEnd),
                MessageClass::create_segment_type(self.ts, message, MessageSegment::MessageItem),
            ],
        )
    }

    fn create_stream_type(&self, message: &MessagePlan<'_>) -> TSType<'a> {
        self.ts.create_type(
            self.ts.import_runtime(RESPONSE_WRITER),
            vec![
                MessageClass::create_segment_type(self.ts, message, MessageSegment::ResponseStart),
                MessageClass::create_segment_type(self.ts, message, MessageSegment::ResponseItem),
            ],
        )
    }

    fn generate_router(&self) -> Statement<'a> {
        let ts = self.ts;
        let peer = self.plan.local_peer();
        let next_name = ts.import_runtime(NEXT);
        let route_context_name = ts.import_runtime(ROUTE_CONTEXT);
        let route_result_name = ts.import_runtime(ROUTE_RESULT);
        // A protocol identifier cannot start with an underscore.
        let routed_message_name = if ts.is_reserved(ROUTED_MESSAGE) {
            "_M"
        } else {
            ROUTED_MESSAGE
        };
        let create_routed_message_type = || ts.create_type(routed_message_name, Vec::new());
        let create_next_parameter =
            |output| Parameter::new("next", ts.create_type(next_name, vec![output]));
        let mut elements: Vec<_> = self
            .plan
            .collect_inbound_messages()
            .map(|message| {
                let create_output_type = || Self::create_output_type(ts, message);
                let mut parameters = vec![Parameter::new(
                    "message",
                    ts.create_type(&message.message.name, Vec::new()),
                )];

                if message.stream.is_some() {
                    parameters.push(Parameter::new("_items", self.create_items_type(message)));
                }

                if message.response_stream().is_some() {
                    parameters.push(Parameter::new("_stream", self.create_stream_type(message)));
                }

                parameters.push(create_next_parameter(create_output_type()));
                if message.has_response() {
                    parameters.push(Parameter::new(
                        "_context",
                        ts.create_type(route_context_name, Vec::new()),
                    ));
                }

                ts.create_method(
                    SPAN,
                    &Symbol::Handler(message.message).name().to_camel(),
                    parameters,
                    ts.create_union_type(vec![
                        create_output_type(),
                        ts.create_global_type(PROMISE, vec![create_output_type()]),
                    ]),
                    vec![ts.create_return(Some(ts.create_call(ts.create_id("next"), Vec::new())))],
                    ClassMemberModifiers::NONE,
                )
            })
            .collect();
        let create_context_member =
            |property: &str| ts.create_member(ts.create_id("context"), property);
        let cases = self
            .plan
            .collect_inbound_messages()
            .map(|message| {
                let name = &message.message.name;
                let mut arguments =
                    vec![ts.create_as(ts.create_id("message"), ts.create_type(name, Vec::new()))];

                if message.stream.is_some() {
                    arguments.push(ts.create_as(
                        create_context_member("incomingStream"),
                        self.create_items_type(message),
                    ));
                }

                if message.response_stream().is_some() {
                    arguments.push(ts.create_as(
                        create_context_member("responseWriter"),
                        self.create_stream_type(message),
                    ));
                }

                arguments.push(ts.create_as(
                    ts.create_id("next"),
                    ts.create_type(next_name, vec![Self::create_output_type(ts, message)]),
                ));
                if message.has_response() {
                    arguments.push(ts.create_id("context"));
                }

                let handle_call = ts.create_method_call(
                    ts.create_this(),
                    &Symbol::Handler(message.message).name().to_camel(),
                    arguments,
                );
                let route_type =
                    ts.create_type(route_result_name, vec![create_routed_message_type()]);

                (
                    ts.create_member(ts.create_id(name), "id"),
                    vec![ts.create_return(Some(ts.create_as(handle_call, route_type)))],
                )
            })
            .collect::<Vec<_>>();
        let forward_statement =
            ts.create_return(Some(ts.create_call(ts.create_id("next"), Vec::new())));
        let context_name = if self
            .plan
            .collect_inbound_messages()
            .any(duplex_protocol::MessagePlan::has_response)
        {
            "context"
        } else {
            "_context"
        };
        let (type_id, message, body) = if cases.is_empty() {
            ("_typeId", "_message", vec![forward_statement])
        } else {
            (
                "typeId",
                "message",
                vec![ts.create_switch(ts.create_id("typeId"), cases, vec![forward_statement])],
            )
        };

        elements.push(ts.create_generic_method(
            "route",
            vec![TypeParameter {
                name: routed_message_name,
                constraint:
                    ts.create_type(ts.import_runtime(INBOUND), self.create_peer_arguments()),
            }],
            vec![
                Parameter::new(type_id, ts.create_number_type()),
                Parameter::new(message, create_routed_message_type()),
                create_next_parameter(
                    ts.create_type(ts.import_runtime(REPLY), vec![create_routed_message_type()]),
                ),
                Parameter::new(context_name, ts.create_type(route_context_name, Vec::new())),
            ],
            ts.create_type(route_result_name, vec![create_routed_message_type()]),
            body,
            ClassMemberModifiers::OVERRIDE,
        ));

        ts.create_class(
            SPAN,
            &Symbol::Router(peer).to_pascal(),
            true,
            Some(self.create_base(ROUTER)),
            elements,
        )
    }

    fn generate_channel(&self) -> Statement<'a> {
        let ts = self.ts;
        let peer = self.plan.local_peer();
        let protocol = &self.plan.protocol().name;
        let (base, options_name) = match self.plan.role {
            Role::Client => (CLIENT_CHANNEL, CLIENT_OPTIONS),
            Role::Provider => (PROVIDER_CHANNEL, PROVIDER_OPTIONS),
        };
        let requires_open_options = self.plan.role == Role::Client && self.plan.plan.open.is_some();
        let options_type = ts.create_type(
            ts.import_runtime(options_name),
            self.create_peer_arguments(),
        );
        let options_parameter = if requires_open_options {
            Parameter::new("options", options_type)
        } else {
            Parameter::new_optional("options", options_type)
        };
        let parameters = vec![
            Parameter::new(
                "transport",
                ts.create_type(ts.import_runtime(TRANSPORT), Vec::new()),
            ),
            options_parameter,
        ];
        let arguments = vec![
            ts.create_id("transport"),
            ts.create_id(protocol),
            ts.create_path(&self.format_peer_path()),
            ts.create_id("options"),
        ];
        let constructor = ts.create_constructor(
            parameters,
            vec![ts.create_expression_statement(ts.create_call(ts.create_super(), arguments))],
        );

        ts.create_class(
            SPAN,
            &Symbol::Channel(peer).to_pascal(),
            false,
            Some(self.create_base(base)),
            vec![constructor],
        )
    }
}
