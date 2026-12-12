use duplex_protocol::{MessagePlan, MessageSegment, Role, RolePlan, Symbol};
use oxc_ast::ast::{Statement, TSType};
use oxc_span::SPAN;
use typedef_ts::{ClassMemberModifiers, Parameter, Ts, TypeParameter};

use super::handshake::HandshakeClass;
use super::message::MessageClass;

const ROUTER: &str = "Router";
const CHANNEL: &str = "Channel";
const NEXT: &str = "NextHandler";
const INBOUND: &str = "Inbound";
const REPLY: &str = "Reply";
const ROUTE_RESULT: &str = "RouteResult";
const ROUTED_MESSAGE: &str = "M";
const PROMISE: &str = "Promise";
const DRIVER: &str = "Driver";
const TRANSPORT: &str = "Transport";
const CHANNEL_OPTIONS: &str = "ChannelOptions";
const ROUTE_CONTEXT: &str = "RouteContext";
const INCOMING_STREAM: &str = "IncomingStream";
const RESPONSE_WRITER: &str = "ResponseWriter";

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
        plan.collect_inbound_messages().next().is_some() || Self::handles_open(plan)
    }

    fn handles_open(plan: RolePlan<'_, '_>) -> bool {
        plan.role == Role::Provider && plan.plan.protocol.handshake.is_declared()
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
        base: &str,
    ) -> (oxc_ast::ast::Expression<'a>, Vec<oxc_ast::ast::TSType<'a>>) {
        (self.ts.create_id(base), self.create_peer_arguments())
    }

    fn create_routed_message_type(ts: &Ts<'a>) -> TSType<'a> {
        ts.create_type(ROUTED_MESSAGE, Vec::new())
    }

    fn create_output_type(ts: &Ts<'a>, message: &MessagePlan<'_>) -> TSType<'a> {
        MessageClass::create_segment_type(ts, message, MessageSegment::ResponseEnd)
    }

    fn create_items_type(ts: &Ts<'a>, message: &MessagePlan<'_>) -> TSType<'a> {
        ts.create_type(
            INCOMING_STREAM,
            vec![
                MessageClass::create_segment_type(ts, message, MessageSegment::MessageEnd),
                MessageClass::create_segment_type(ts, message, MessageSegment::MessageItem),
            ],
        )
    }

    fn create_stream_type(ts: &Ts<'a>, message: &MessagePlan<'_>) -> TSType<'a> {
        ts.create_type(
            RESPONSE_WRITER,
            vec![
                MessageClass::create_segment_type(ts, message, MessageSegment::ResponseStart),
                MessageClass::create_segment_type(ts, message, MessageSegment::ResponseItem),
            ],
        )
    }

    fn generate_router(&self) -> Statement<'a> {
        let ts = self.ts;
        let peer = self.plan.local_peer();
        let create_next_parameter =
            |output| Parameter::new("next", ts.create_type(NEXT, vec![output]));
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
                    parameters.push(Parameter::new(
                        "_items",
                        Self::create_items_type(ts, message),
                    ));
                }

                if message.response_stream().is_some() {
                    parameters.push(Parameter::new(
                        "_stream",
                        Self::create_stream_type(ts, message),
                    ));
                }

                parameters.push(create_next_parameter(create_output_type()));
                if message.has_response() {
                    parameters.push(Parameter::new(
                        "_context",
                        ts.create_type(ROUTE_CONTEXT, Vec::new()),
                    ));
                }

                ts.create_method(
                    SPAN,
                    &Symbol::Handler(message.message).name().to_camel(),
                    parameters,
                    ts.create_union_type(vec![
                        create_output_type(),
                        ts.create_type(PROMISE, vec![create_output_type()]),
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
                        Self::create_items_type(ts, message),
                    ));
                }

                if message.response_stream().is_some() {
                    arguments.push(ts.create_as(
                        create_context_member("responseWriter"),
                        Self::create_stream_type(ts, message),
                    ));
                }

                arguments.push(ts.create_as(
                    ts.create_id("next"),
                    ts.create_type(NEXT, vec![Self::create_output_type(ts, message)]),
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
                    ts.create_type(ROUTE_RESULT, vec![Self::create_routed_message_type(ts)]);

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

        elements.extend(self.generate_open_methods());
        elements.push(ts.create_generic_method(
            "route",
            vec![TypeParameter {
                name: ROUTED_MESSAGE,
                constraint: ts.create_type(INBOUND, self.create_peer_arguments()),
            }],
            vec![
                Parameter::new(type_id, ts.create_number_type()),
                Parameter::new(message, Self::create_routed_message_type(ts)),
                create_next_parameter(
                    ts.create_type(REPLY, vec![Self::create_routed_message_type(ts)]),
                ),
                Parameter::new(context_name, ts.create_type(ROUTE_CONTEXT, Vec::new())),
            ],
            ts.create_type(ROUTE_RESULT, vec![Self::create_routed_message_type(ts)]),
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

    fn generate_open_methods(&self) -> Vec<oxc_ast::ast::ClassElement<'a>> {
        let ts = self.ts;
        let plan = self.plan.plan;

        if !Self::handles_open(self.plan) {
            return Vec::new();
        }

        let create_open_type = || HandshakeClass::generate_payload(ts, plan.open.as_ref());
        let create_ack_type = || HandshakeClass::generate_payload(ts, plan.ack.as_ref());
        let connect_method = ts.create_abstract_method(
            "handleConnect",
            vec![Parameter::new("open", create_open_type())],
            ts.create_union_type(vec![
                create_ack_type(),
                ts.create_type(PROMISE, vec![create_ack_type()]),
            ]),
        );
        let route_open_method = ts.create_method(
            SPAN,
            "routeOpen",
            vec![
                Parameter::new("open", create_open_type()),
                Parameter::new("_next", ts.create_type(NEXT, vec![create_ack_type()])),
            ],
            ts.create_union_type(vec![
                create_ack_type(),
                ts.create_type(PROMISE, vec![create_ack_type()]),
            ]),
            vec![ts.create_return(Some(ts.create_method_call(
                ts.create_this(),
                "handleConnect",
                vec![ts.create_id("open")],
            )))],
            ClassMemberModifiers::OVERRIDE,
        );

        vec![connect_method, route_open_method]
    }

    fn generate_channel(&self) -> Statement<'a> {
        let ts = self.ts;
        let peer = self.plan.local_peer();
        let protocol = &self.plan.protocol().name;
        let has_open_payload = self.plan.role == Role::Client && self.plan.plan.open.is_some();
        let transport = ts.create_union_type(vec![
            ts.create_type(TRANSPORT, Vec::new()),
            ts.create_type(DRIVER, Vec::new()),
        ]);
        let mut parameters = vec![Parameter::new("transport", transport)];
        let mut arguments = vec![
            ts.create_id("transport"),
            ts.create_id(protocol),
            ts.create_path(&self.format_peer_path()),
        ];

        if has_open_payload {
            parameters.push(Parameter::new(
                "open",
                HandshakeClass::generate_payload(ts, self.plan.plan.open.as_ref()),
            ));
        }

        parameters.push(Parameter::new_optional(
            "options",
            ts.create_type(CHANNEL_OPTIONS, Vec::new()),
        ));
        arguments.push(ts.create_id("options"));
        if has_open_payload {
            arguments.push(ts.create_id("open"));
        }

        let constructor = ts.create_constructor(
            parameters,
            vec![ts.create_expression_statement(ts.create_call(ts.create_super(), arguments))],
        );

        ts.create_class(
            SPAN,
            &Symbol::Channel(peer).to_pascal(),
            false,
            Some(self.create_base(CHANNEL)),
            vec![constructor],
        )
    }
}
