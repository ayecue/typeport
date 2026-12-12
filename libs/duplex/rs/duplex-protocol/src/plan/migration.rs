use typedef_schema::{
    DefinitionError, Direction, Field, Renamable, Rewrite, Span, TypeConversion, TypeMigration,
    TypeShape, VersionMigration,
};

use super::{MessagePlan, Plan, ProtocolPlan};
use crate::model::{Message, Role};
use crate::names::MessageSegment;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MigrationPlanError {
    #[error("a migration requires both majors to declare a protocol")]
    NoProtocol,
    #[error(
        "the handshake's `{0}` payload differs between the majors; providers read and write it in their own major's format, so it can't change between majors a migration connects"
    )]
    HandshakeMismatch(&'static str),
    #[error(transparent)]
    Renames(#[from] DefinitionError),
}

#[derive(Debug, Clone)]
pub struct MigrationPlan<'p, 'd> {
    pub older_plan: &'p Plan<'d>,
    pub newer_plan: &'p Plan<'d>,
    pub older_protocol: &'p ProtocolPlan<'d>,
    pub newer_protocol: &'p ProtocolPlan<'d>,
    pub types: TypeMigration<'d>,
    pub messages: Vec<MessageMigration<'p, 'd>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageMigration<'p, 'd> {
    pub older_message: &'p MessagePlan<'d>,
    pub newer_message: &'p MessagePlan<'d>,
    pub message: Rewrite<&'p MessagePlan<'d>>,
    pub segments: Vec<(MessageSegment, Rewrite<&'p TypeShape<'d>>)>,
    pub passthrough_segments: Vec<MessageSegment>,
}

impl<'p, 'd> MessageMigration<'p, 'd> {
    #[must_use]
    pub fn find_segment(&self, segment: MessageSegment) -> Option<&Rewrite<&'p TypeShape<'d>>> {
        self.segments
            .iter()
            .find(|(segment_kind, _)| *segment_kind == segment)
            .map(|(_, rewrite)| rewrite)
    }
}

impl Renamable for Message {
    fn name(&self) -> &str {
        &self.name
    }

    fn previous_name(&self) -> Option<&str> {
        self.previous_name.as_deref()
    }

    fn span(&self) -> Span {
        self.span
    }
}

impl<'p, 'd> MigrationPlan<'p, 'd> {
    pub fn new(
        older_plan: &'p Plan<'d>,
        newer_plan: &'p Plan<'d>,
        rules: &'d VersionMigration,
    ) -> Result<Self, MigrationPlanError> {
        let (Some(older_protocol), Some(newer_protocol)) =
            (older_plan.protocol.as_ref(), newer_plan.protocol.as_ref())
        else {
            return Err(MigrationPlanError::NoProtocol);
        };
        let types = TypeMigration::new(
            older_plan.layout.schema(),
            newer_plan.layout.schema(),
            rules,
        )?;
        let messages = older_protocol
            .messages
            .iter()
            .filter_map(|older_message| {
                let newer_message = Self::find_newer_message(newer_protocol, older_message)?;

                Some(Self::plan_message(&types, older_message, newer_message))
            })
            .collect();
        let plan = Self {
            older_plan,
            newer_plan,
            older_protocol,
            newer_protocol,
            types,
            messages,
        };

        plan.verify_handshake()?;

        Ok(plan)
    }

    fn find_newer_message(
        protocol: &'p ProtocolPlan<'d>,
        older_message: &MessagePlan<'d>,
    ) -> Option<&'p MessagePlan<'d>> {
        protocol.messages.iter().find(|newer_message| {
            newer_message.message.receiver == older_message.message.receiver
                && newer_message.message.resolve_previous_name() == older_message.message.name
        })
    }

    fn plan_message(
        types: &TypeMigration<'d>,
        older_message: &'p MessagePlan<'d>,
        newer_message: &'p MessagePlan<'d>,
    ) -> MessageMigration<'p, 'd> {
        let direction = match older_message.message.receiver {
            Role::Provider => Direction::Up,
            Role::Client => Direction::Down,
        };
        let segments = MessageSegment::ALL
            .into_iter()
            .filter_map(|segment| {
                let (older_segment, newer_segment) = (
                    older_message.find_segment(segment)?,
                    newer_message.find_segment(segment)?,
                );
                let direction = if segment.is_response() {
                    direction.reverse()
                } else {
                    direction
                };
                let rewrite = Rewrite::new(direction, older_segment, newer_segment, false);

                Some((
                    segment,
                    Rewrite {
                        automatic: types.is_convertible(direction, rewrite.from, rewrite.to),
                        ..rewrite
                    },
                ))
            })
            .collect();
        let passthrough_segments = MessageSegment::ALL
            .into_iter()
            .filter(|&segment| {
                older_message.has_segment(segment)
                    && newer_message.has_segment(segment)
                    && older_message.find_segment(segment).is_none()
                    && newer_message.find_segment(segment).is_none()
                    && segment != MessageSegment::Message
            })
            .collect();
        let message_rewrite = Rewrite::new(direction, older_message, newer_message, false);
        let is_automatic = types.is_convertible_fields(
            direction,
            (
                &Self::to_path(message_rewrite.from),
                &Self::collect_fields(message_rewrite.from),
            ),
            (
                &Self::to_path(message_rewrite.to),
                &Self::collect_fields(message_rewrite.to),
            ),
        );

        MessageMigration {
            older_message,
            newer_message,
            message: Rewrite {
                automatic: is_automatic,
                ..message_rewrite
            },
            segments,
            passthrough_segments,
        }
    }

    /// `role.Message`, as migration rules name it.
    #[must_use]
    pub fn to_path(message: &MessagePlan<'d>) -> String {
        format!(
            "{}.{}",
            message.message.receiver.keyword(),
            message.message.name
        )
    }

    #[must_use]
    pub fn collect_fields(message: &MessagePlan<'d>) -> Vec<&'d Field> {
        message.message.fields.iter().collect()
    }

    #[must_use]
    pub fn resolve_conversions(&self) -> Vec<TypeConversion<'d>> {
        [Direction::Up, Direction::Down]
            .into_iter()
            .flat_map(|direction| {
                let (source, target) = (
                    self.types.resolve_source(direction),
                    self.types.resolve_target(direction),
                );
                let mut roots: Vec<(TypeShape<'d>, TypeShape<'d>)> = Vec::new();

                for migration in &self.messages {
                    let message = &migration.message;

                    if message.direction == direction && message.automatic {
                        let alignment = TypeMigration::pair_fields(
                            direction,
                            &Self::collect_fields(message.from),
                            &Self::collect_fields(message.to),
                        );

                        roots.extend(alignment.pairs.into_iter().map(|(from_field, to_field)| {
                            (
                                source.resolve_shape(&from_field.ty),
                                target.resolve_shape(&to_field.ty),
                            )
                        }));
                    }

                    roots.extend(
                        migration
                            .segments
                            .iter()
                            .filter(|(_, rewrite)| {
                                rewrite.direction == direction && rewrite.automatic
                            })
                            .map(|(_, rewrite)| (rewrite.from.clone(), rewrite.to.clone())),
                    );
                }

                self.types.resolve_conversions(
                    direction,
                    roots
                        .iter()
                        .map(|(from_shape, to_shape)| (from_shape, to_shape)),
                )
            })
            .collect()
    }

    fn verify_handshake(&self) -> Result<(), MigrationPlanError> {
        let (older_protocol, newer_protocol) = (self.older_protocol, self.newer_protocol);
        let payloads = [
            ("open", &older_protocol.open, &newer_protocol.open),
            ("ack", &older_protocol.ack, &newer_protocol.ack),
            ("refuse", &older_protocol.refusal, &newer_protocol.refusal),
        ];

        for (payload_name, older_payload, newer_payload) in payloads {
            let is_identical = match (older_payload, newer_payload) {
                (None, None) => true,
                (Some(older_payload), Some(newer_payload)) => {
                    self.types.is_identical(older_payload, newer_payload)
                }
                _ => false,
            };

            if !is_identical {
                return Err(MigrationPlanError::HandshakeMismatch(payload_name));
            }
        }

        Ok(())
    }
}
