use typecast_binary_layout::{BinaryLayout, FieldsPlan};
use typedef_schema::{Length, MinorVersionTable, TypeRef, TypeShape, Version};

use crate::model::{
    Definition, Message, Peer, Protocol, Response, ResponseBody, Role, Status, Stream,
};
use crate::names::MessageSegment;

#[derive(Debug, Clone, PartialEq)]
pub struct ProtocolPlan<'d> {
    pub protocol: &'d Protocol,
    pub channel_id: u32,
    pub version: Version,
    pub core: Version,
    pub versions: Vec<VersionPlan<'d>>,
    pub messages: Vec<MessagePlan<'d>>,
    pub open: Option<TypeShape<'d>>,
    pub ack: Option<TypeShape<'d>>,
    pub refusal: Option<TypeShape<'d>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VersionPlan<'d> {
    pub minor: u16,
    pub fingerprint: u32,
    pub status: &'d Status,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessagePlan<'d> {
    pub message: &'d Message,
    pub id: u32,
    pub added_minor: u16,
    pub sender: &'d Peer,
    pub receiver: &'d Peer,
    pub body: FieldsPlan<'d>,
    pub stream: Option<StreamPlan<'d>>,
    pub response: Option<ResponsePlan<'d>>,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResponsePlan<'d> {
    pub body: ResponseBodyPlan<'d>,
    pub failure: Option<TypeShape<'d>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResponseBodyPlan<'d> {
    Value(TypeShape<'d>),
    Stream(StreamPlan<'d>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamPlan<'d> {
    pub start: Option<TypeShape<'d>>,
    pub end: Option<TypeShape<'d>>,
    pub item: TypeShape<'d>,
    pub items: Length,
    pub item_size: Option<u32>,
}

impl<'d> StreamPlan<'d> {
    fn new(definition: &'d Definition, stream: &'d Stream, sender: Role, limit: u32) -> Self {
        let resolve_shape =
            |ty: &'d Option<_>| ty.as_ref().map(|ty| definition.schema.resolve_shape(ty));
        let item_size = definition
            .compute_unspecialized_max_size(&stream.item)
            .map(|size| u32::try_from(size).unwrap_or(u32::MAX));

        Self {
            start: resolve_shape(&stream.start),
            end: resolve_shape(&stream.end),
            item: definition.schema.resolve_shape(&stream.item),
            items: stream.items,
            item_size: match sender {
                Role::Client => Some(item_size.map_or(limit, |size| size.min(limit))),
                Role::Provider => item_size,
            },
        }
    }
}

impl<'d> ResponsePlan<'d> {
    fn new(definition: &'d Definition, response: &'d Response, sender: Role, limit: u32) -> Self {
        Self {
            body: match &response.body {
                ResponseBody::Value(ty) => {
                    ResponseBodyPlan::Value(definition.schema.resolve_shape(ty))
                }
                ResponseBody::Stream(stream) => {
                    ResponseBodyPlan::Stream(StreamPlan::new(definition, stream, sender, limit))
                }
            },
            failure: response
                .failure
                .as_ref()
                .map(|failure| definition.schema.resolve_shape(failure)),
        }
    }
}

impl<'d> ProtocolPlan<'d> {
    pub(crate) fn new(
        major: MinorVersionTable<'d, Definition>,
        layout: &BinaryLayout<'d>,
        protocol: &'d Protocol,
    ) -> Self {
        let latest_minor = major.latest();
        let definition: &'d Definition = &latest_minor.definition;
        let messages = protocol
            .messages()
            .iter()
            .map(|message| {
                let sender = protocol.find_peer(message.sender());
                let receiver = protocol.find_peer(message.receiver);
                let limit = protocol.limit_for(message);

                MessagePlan {
                    message,
                    id: message.id,
                    added_minor: latest_minor.additions.resolve_message_minor(message),
                    sender,
                    receiver,
                    body: layout.plan_fields(&message.fields.iter().collect::<Vec<_>>()),
                    limit,
                    stream: message.stream.as_ref().map(|field| {
                        StreamPlan::new(definition, &field.stream, sender.role, limit)
                    }),
                    response: message.response.as_ref().map(|response| {
                        ResponsePlan::new(definition, response, receiver.role, limit)
                    }),
                }
            })
            .collect();
        let Some(core) = definition.core() else {
            unreachable!("the constraints give every protocol a core");
        };
        let resolve_shape = |payload: &'d Option<_>| {
            payload
                .as_ref()
                .map(|payload| definition.schema.resolve_shape(payload))
        };

        Self {
            protocol,
            channel_id: protocol.channel_id(),
            version: latest_minor.version,
            core,
            versions: major
                .versions()
                .iter()
                .map(|version| VersionPlan {
                    minor: version.version.minor,
                    fingerprint: version.fingerprint,
                    status: version.definition.status(),
                })
                .collect(),
            messages,
            open: resolve_shape(&protocol.handshake.open),
            ack: resolve_shape(&protocol.handshake.ack),
            refusal: resolve_shape(&protocol.handshake.refusal),
        }
    }

    #[must_use]
    pub fn select_role(&self, role: Role) -> RolePlan<'_, 'd> {
        RolePlan { plan: self, role }
    }

    pub fn collect_inbound_messages(&self, role: Role) -> impl Iterator<Item = &MessagePlan<'d>> {
        self.messages
            .iter()
            .filter(move |message| message.message.receiver == role)
    }
}

impl<'d> MessagePlan<'d> {
    #[must_use]
    pub fn has_response(&self) -> bool {
        self.response.is_some()
    }

    #[must_use]
    pub fn response_value(&self) -> Option<&TypeShape<'d>> {
        match &self.response.as_ref()?.body {
            ResponseBodyPlan::Value(value) => Some(value),
            ResponseBodyPlan::Stream(_) => None,
        }
    }

    #[must_use]
    pub fn response_stream(&self) -> Option<&StreamPlan<'d>> {
        match &self.response.as_ref()?.body {
            ResponseBodyPlan::Value(_) => None,
            ResponseBodyPlan::Stream(stream) => Some(stream),
        }
    }

    #[must_use]
    pub fn failure(&self) -> Option<&TypeShape<'d>> {
        self.response.as_ref()?.failure.as_ref()
    }

    #[must_use]
    pub fn has_segment(&self, segment: MessageSegment) -> bool {
        match segment {
            MessageSegment::Message => true,
            MessageSegment::MessageItem | MessageSegment::MessageEnd => self.stream.is_some(),
            MessageSegment::ResponseEnd => self.response.is_some(),
            MessageSegment::ResponseStart | MessageSegment::ResponseItem => {
                self.response_stream().is_some()
            }
            MessageSegment::Failure => self.failure().is_some(),
        }
    }

    #[must_use]
    pub fn find_segment(&self, segment: MessageSegment) -> Option<&TypeShape<'d>> {
        match segment {
            MessageSegment::Message => None,
            MessageSegment::MessageItem => self.stream.as_ref().map(|stream| &stream.item),
            MessageSegment::MessageEnd => self.stream.as_ref()?.end.as_ref(),
            MessageSegment::ResponseEnd => match &self.response.as_ref()?.body {
                ResponseBodyPlan::Value(value) => Some(value),
                ResponseBodyPlan::Stream(stream) => stream.end.as_ref(),
            },
            MessageSegment::ResponseStart => self.response_stream()?.start.as_ref(),
            MessageSegment::ResponseItem => self.response_stream().map(|stream| &stream.item),
            MessageSegment::Failure => self.failure(),
        }
    }

    #[must_use]
    pub fn find_segment_type(&self, segment: MessageSegment) -> Option<&'d TypeRef> {
        let message = self.message;
        let response = message.response.as_ref();
        let response_stream = response.and_then(|response| match &response.body {
            ResponseBody::Value(_) => None,
            ResponseBody::Stream(stream) => Some(stream),
        });

        match segment {
            MessageSegment::Message => None,
            MessageSegment::MessageItem => {
                message.stream.as_ref().map(|stream| &stream.stream.item)
            }
            MessageSegment::MessageEnd => message.stream.as_ref()?.stream.end.as_ref(),
            MessageSegment::ResponseEnd => match &response?.body {
                ResponseBody::Value(value) => Some(value),
                ResponseBody::Stream(stream) => stream.end.as_ref(),
            },
            MessageSegment::ResponseStart => response_stream?.start.as_ref(),
            MessageSegment::ResponseItem => response_stream.map(|stream| &stream.item),
            MessageSegment::Failure => response?.failure.as_ref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RolePlan<'p, 'd> {
    pub plan: &'p ProtocolPlan<'d>,
    pub role: Role,
}

impl<'p, 'd> RolePlan<'p, 'd> {
    #[must_use]
    pub fn protocol(&self) -> &'d Protocol {
        self.plan.protocol
    }

    #[must_use]
    pub fn local_peer(&self) -> &'d Peer {
        self.plan.protocol.find_peer(self.role)
    }

    #[must_use]
    pub fn remote_peer(&self) -> &'d Peer {
        self.plan.protocol.find_peer(self.role.remote_role())
    }

    pub fn collect_inbound_messages(
        &self,
    ) -> impl Iterator<Item = &'p MessagePlan<'d>> + use<'p, 'd> {
        self.plan.collect_inbound_messages(self.role)
    }
}
