use std::collections::HashSet;

use typecast_binary_layout::{FieldsPlan, PayloadPlan, TypeContent};
use typedef_schema::{
    DefinitionError, Direction, Field, Renamable, Rewrite, Schema, Span, TypeConversion,
    TypeMigration, TypeShape, VersionMigration,
};

use super::{MessagePlan, Plan, ProtocolPlan};
use crate::model::{Message, Role};
use crate::names::MessageSegment;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MigrationPlanError {
    #[error("a migration requires both majors to declare a protocol")]
    NoProtocol,
    #[error(transparent)]
    Renames(#[from] DefinitionError),
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandshakePayloadMigration<'p, 'd> {
    pub direction: Direction,
    pub older: Option<&'p TypeShape<'d>>,
    pub newer: Option<&'p TypeShape<'d>>,
    pub automatic: bool,
    pub wire_identical: bool,
}

impl HandshakePayloadMigration<'_, '_> {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.older.is_none() && self.newer.is_none()
    }

    #[must_use]
    pub fn requires_migration(&self) -> bool {
        !self.is_empty() && !self.wire_identical
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandshakeMigration<'p, 'd> {
    pub open: HandshakePayloadMigration<'p, 'd>,
    pub ack: HandshakePayloadMigration<'p, 'd>,
    pub refusal: HandshakePayloadMigration<'p, 'd>,
}

impl HandshakeMigration<'_, '_> {
    #[must_use]
    pub fn is_wire_identical(&self) -> bool {
        self.open.wire_identical && self.ack.wire_identical && self.refusal.wire_identical
    }
}

#[derive(Debug, Clone)]
pub struct MigrationPlan<'p, 'd> {
    pub older_plan: &'p Plan<'d>,
    pub newer_plan: &'p Plan<'d>,
    pub older_protocol: &'p ProtocolPlan<'d>,
    pub newer_protocol: &'p ProtocolPlan<'d>,
    pub types: TypeMigration<'d>,
    pub handshake: HandshakeMigration<'p, 'd>,
    pub messages: Vec<MessageMigration<'p, 'd>>,
    pub manual: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageMigration<'p, 'd> {
    pub older_message: &'p MessagePlan<'d>,
    pub newer_message: &'p MessagePlan<'d>,
    pub message: Rewrite<&'p MessagePlan<'d>>,
    pub message_wire_identical: bool,
    pub segments: Vec<(MessageSegment, Rewrite<&'p TypeShape<'d>>)>,
    pub wire_identical_segments: Vec<MessageSegment>,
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

    #[must_use]
    pub fn is_segment_wire_identical(&self, segment: MessageSegment) -> bool {
        self.wire_identical_segments.contains(&segment)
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
        Self::build(older_plan, newer_plan, rules, false)
    }

    pub fn new_manual(
        older_plan: &'p Plan<'d>,
        newer_plan: &'p Plan<'d>,
        rules: &'d VersionMigration,
    ) -> Result<Self, MigrationPlanError> {
        Self::build(older_plan, newer_plan, rules, true)
    }

    fn build(
        older_plan: &'p Plan<'d>,
        newer_plan: &'p Plan<'d>,
        rules: &'d VersionMigration,
        manual: bool,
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
        let handshake = Self::plan_handshake(
            older_plan,
            newer_plan,
            older_protocol,
            newer_protocol,
            &types,
            manual,
        );
        let messages = older_protocol
            .messages
            .iter()
            .filter_map(|older_message| {
                let newer_message = Self::find_newer_message(newer_protocol, older_message)?;

                Some(Self::plan_message(
                    older_plan,
                    newer_plan,
                    &types,
                    older_message,
                    newer_message,
                    manual,
                ))
            })
            .collect();

        Ok(Self {
            older_plan,
            newer_plan,
            older_protocol,
            newer_protocol,
            types,
            handshake,
            messages,
            manual,
        })
    }

    fn plan_handshake(
        older_plan: &'p Plan<'d>,
        newer_plan: &'p Plan<'d>,
        older_protocol: &'p ProtocolPlan<'d>,
        newer_protocol: &'p ProtocolPlan<'d>,
        types: &TypeMigration<'d>,
        manual: bool,
    ) -> HandshakeMigration<'p, 'd> {
        let plan_payload = |direction: Direction,
                            older: Option<&'p TypeShape<'d>>,
                            newer: Option<&'p TypeShape<'d>>| {
            match (older, newer) {
                (None, None) => HandshakePayloadMigration {
                    direction,
                    older: None,
                    newer: None,
                    automatic: true,
                    wire_identical: true,
                },
                (Some(older_shape), Some(newer_shape)) => {
                    let wire_identical = !manual
                        && Self::check_wire_identical_shape(
                            older_plan,
                            newer_plan,
                            older_shape,
                            newer_shape,
                            &mut HashSet::new(),
                        );
                    let (from_shape, to_shape) = match direction {
                        Direction::Up => (older_shape, newer_shape),
                        Direction::Down => (newer_shape, older_shape),
                    };
                    let automatic =
                        !manual && types.is_convertible(direction, from_shape, to_shape);

                    HandshakePayloadMigration {
                        direction,
                        older: Some(older_shape),
                        newer: Some(newer_shape),
                        automatic,
                        wire_identical,
                    }
                }
                (older, newer) => HandshakePayloadMigration {
                    direction,
                    older,
                    newer,
                    automatic: false,
                    wire_identical: false,
                },
            }
        };

        HandshakeMigration {
            open: plan_payload(
                Direction::Up,
                older_protocol.open.as_ref(),
                newer_protocol.open.as_ref(),
            ),
            ack: plan_payload(
                Direction::Down,
                older_protocol.ack.as_ref(),
                newer_protocol.ack.as_ref(),
            ),
            refusal: plan_payload(
                Direction::Down,
                older_protocol.refusal.as_ref(),
                newer_protocol.refusal.as_ref(),
            ),
        }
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
        older_plan: &'p Plan<'d>,
        newer_plan: &'p Plan<'d>,
        types: &TypeMigration<'d>,
        older_message: &'p MessagePlan<'d>,
        newer_message: &'p MessagePlan<'d>,
        manual: bool,
    ) -> MessageMigration<'p, 'd> {
        let direction = match older_message.message.receiver {
            Role::Provider => Direction::Up,
            Role::Client => Direction::Down,
        };
        let mut wire_identical_segments = Vec::new();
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
                let automatic =
                    !manual && types.is_convertible(direction, rewrite.from, rewrite.to);
                let is_identical = !manual
                    && Self::check_wire_identical_shape(
                        older_plan,
                        newer_plan,
                        older_segment,
                        newer_segment,
                        &mut HashSet::new(),
                    );

                if is_identical {
                    wire_identical_segments.push(segment);
                }

                Some((
                    segment,
                    Rewrite {
                        automatic,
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
        let is_automatic = !manual
            && types.is_convertible_fields(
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
        let rules = types.rules().find_rule_set(direction);
        let has_manual_field = Self::collect_fields(message_rewrite.to)
            .iter()
            .any(|field| {
                rules.is_field_manual(&format!(
                    "{}.{}",
                    Self::to_path(message_rewrite.to),
                    field.name
                ))
            });
        let message_wire_identical = !manual
            && !has_manual_field
            && Self::check_wire_identical_fields(
                older_plan,
                newer_plan,
                &older_message.body,
                &newer_message.body,
                &mut HashSet::new(),
            );

        MessageMigration {
            older_message,
            newer_message,
            message: Rewrite {
                automatic: is_automatic,
                ..message_rewrite
            },
            message_wire_identical,
            segments,
            wire_identical_segments,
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
        if self.manual {
            return Vec::new();
        }

        [Direction::Up, Direction::Down]
            .into_iter()
            .flat_map(|direction| {
                let (source, target) = (
                    self.types.resolve_source(direction),
                    self.types.resolve_target(direction),
                );
                let rules = self.types.rules().find_rule_set(direction);
                let mut roots: Vec<(TypeShape<'d>, TypeShape<'d>)> = Vec::new();

                for payload in [
                    &self.handshake.open,
                    &self.handshake.ack,
                    &self.handshake.refusal,
                ] {
                    if payload.direction == direction
                        && payload.automatic
                        && let (Some(older_shape), Some(newer_shape)) =
                            (payload.older, payload.newer)
                    {
                        let pair = match direction {
                            Direction::Up => (older_shape.clone(), newer_shape.clone()),
                            Direction::Down => (newer_shape.clone(), older_shape.clone()),
                        };

                        roots.push(pair);
                    }
                }

                for migration in &self.messages {
                    let message = &migration.message;

                    if message.direction == direction && message.automatic {
                        let to_path = Self::to_path(message.to);
                        let alignment = self.types.align_schema_fields(
                            direction,
                            &Self::collect_fields(message.from),
                            &Self::collect_fields(message.to),
                        );

                        roots.extend(alignment.pairs.into_iter().filter_map(
                            |(from_field, to_field)| {
                                if rules.is_field_manual(&format!(
                                    "{to_path}.{}",
                                    to_field.top_field().name
                                )) {
                                    return None;
                                }

                                Some((
                                    source.resolve_shape(from_field.field.ty.non_null()),
                                    target.resolve_shape(to_field.field.ty.non_null()),
                                ))
                            },
                        ));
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

    fn check_wire_identical_shape(
        older_plan: &Plan<'d>,
        newer_plan: &Plan<'d>,
        older: &TypeShape<'d>,
        newer: &TypeShape<'d>,
        trail: &mut HashSet<String>,
    ) -> bool {
        if older_plan.encoding_revision != newer_plan.encoding_revision
            || older_plan.layout.flag_width() != newer_plan.layout.flag_width()
        {
            return false;
        }

        match (older, newer) {
            (TypeShape::Bool, TypeShape::Bool) | (TypeShape::Char, TypeShape::Char) => true,
            (
                TypeShape::String(old_encoding, old_req),
                TypeShape::String(new_encoding, new_req),
            ) => old_encoding == new_encoding && old_req == new_req,
            (TypeShape::Bytes(old_len), TypeShape::Bytes(new_len)) => old_len == new_len,
            (TypeShape::Number(old_kind, old_bounds), TypeShape::Number(new_kind, new_bounds)) => {
                old_kind == new_kind
                    && Schema::resolve_bounds(*old_kind, old_bounds).ok()
                        == Schema::resolve_bounds(*new_kind, new_bounds).ok()
            }
            (TypeShape::List(older, old_len), TypeShape::List(newer, new_len)) => {
                old_len == new_len
                    && Self::check_wire_identical_shape(older_plan, newer_plan, older, newer, trail)
            }
            (TypeShape::Nullable(older), TypeShape::Nullable(newer)) => {
                Self::check_wire_identical_shape(older_plan, newer_plan, older, newer, trail)
            }
            (
                TypeShape::Record {
                    key: older_key,
                    value: older,
                    length: old_len,
                },
                TypeShape::Record {
                    key: newer_key,
                    value: newer,
                    length: new_len,
                },
            ) => {
                old_len == new_len
                    && Self::check_wire_identical_shape(
                        older_plan, newer_plan, older_key, newer_key, trail,
                    )
                    && Self::check_wire_identical_shape(older_plan, newer_plan, older, newer, trail)
            }
            (TypeShape::Struct(older_name), TypeShape::Struct(newer_name))
            | (TypeShape::Union(older_name), TypeShape::Union(newer_name))
            | (TypeShape::Enumeration(older_name), TypeShape::Enumeration(newer_name)) => {
                if older_name != newer_name {
                    return false;
                }

                if !trail.insert((*older_name).to_owned()) {
                    return true;
                }

                let (Some(older_type), Some(newer_type)) = (
                    older_plan.layout.find_type(older_name),
                    newer_plan.layout.find_type(newer_name),
                ) else {
                    return false;
                };

                match (&older_type.content, &newer_type.content) {
                    (TypeContent::Struct(older_fields), TypeContent::Struct(newer_fields)) => {
                        Self::check_wire_identical_fields(
                            older_plan,
                            newer_plan,
                            older_fields,
                            newer_fields,
                            trail,
                        )
                    }
                    (TypeContent::Union(older_union), TypeContent::Union(newer_union)) => {
                        older_union.tag == newer_union.tag
                            && older_union.variants.len() == newer_union.variants.len()
                            && older_union.variants.iter().zip(&newer_union.variants).all(
                                |(ov, nv)| {
                                    ov.index == nv.index
                                        && ov.since == nv.since
                                        && ov.variant.name == nv.variant.name
                                        && match (&ov.payload, &nv.payload) {
                                            (PayloadPlan::Unit, PayloadPlan::Unit) => true,
                                            (
                                                PayloadPlan::Value(o_shape),
                                                PayloadPlan::Value(n_shape),
                                            ) => Self::check_wire_identical_shape(
                                                older_plan, newer_plan, o_shape, n_shape, trail,
                                            ),
                                            (
                                                PayloadPlan::Fields(o_fields),
                                                PayloadPlan::Fields(n_fields),
                                            ) => Self::check_wire_identical_fields(
                                                older_plan, newer_plan, o_fields, n_fields, trail,
                                            ),
                                            _ => false,
                                        }
                                },
                            )
                    }
                    (
                        TypeContent::Enumeration(older_enum),
                        TypeContent::Enumeration(newer_enum),
                    ) => {
                        older_enum.tag == newer_enum.tag
                            && older_enum.members.len() == newer_enum.members.len()
                            && older_enum
                                .members
                                .iter()
                                .zip(&newer_enum.members)
                                .all(|(om, nm)| {
                                    om.ordinal == nm.ordinal
                                        && om.value == nm.value
                                        && om.since == nm.since
                                        && om.member.name == nm.member.name
                                })
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn check_wire_identical_fields(
        older_plan: &Plan<'d>,
        newer_plan: &Plan<'d>,
        older: &FieldsPlan<'d>,
        newer: &FieldsPlan<'d>,
        trail: &mut HashSet<String>,
    ) -> bool {
        if older_plan.encoding_revision != newer_plan.encoding_revision
            || older_plan.layout.flag_width() != newer_plan.layout.flag_width()
            || older.blocks.len() != newer.blocks.len()
        {
            return false;
        }

        let older_schema = older_plan.layout.schema();
        let newer_schema = newer_plan.layout.schema();

        older.blocks.iter().zip(&newer.blocks).all(|(ob, nb)| {
            ob.since == nb.since
                && ob.flags == nb.flags
                && ob.fields.len() == nb.fields.len()
                && ob.fields.iter().zip(&nb.fields).all(|(of, nf)| {
                    of.presence == nf.presence
                        && of.field.name == nf.field.name
                        && of.field.optional == nf.field.optional
                        && of.field.flatten == nf.field.flatten
                        && Self::check_wire_identical_shape(
                            older_plan,
                            newer_plan,
                            &older_schema.resolve_shape(&of.field.ty),
                            &newer_schema.resolve_shape(&nf.field.ty),
                            trail,
                        )
                })
        })
    }
}
