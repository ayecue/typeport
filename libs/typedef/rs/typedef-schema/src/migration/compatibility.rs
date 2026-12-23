use std::collections::HashSet;

use super::{ConversionKind, Direction, TypeMigration};
use crate::model::{Field, Member, Payload, TypeDeclaration, TypeKind, TypeShape, Variant};

impl TypeMigration<'_> {
    #[must_use]
    pub fn is_convertible(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
    ) -> bool {
        match (from, to) {
            (TypeShape::Bool, TypeShape::Bool)
            | (TypeShape::Char, TypeShape::Char)
            | (TypeShape::String(..), TypeShape::String(..))
            | (TypeShape::Bytes(_), TypeShape::Bytes(_)) => true,
            (TypeShape::Number(from, _), TypeShape::Number(to, _)) => from == to,
            (TypeShape::List(from, _), TypeShape::List(to, _))
            | (TypeShape::Nullable(from), TypeShape::Nullable(to)) => {
                self.is_convertible(direction, from, to)
            }
            (
                TypeShape::Record {
                    key: from_key,
                    value: from,
                    ..
                },
                TypeShape::Record {
                    key: to_key,
                    value: to,
                    ..
                },
            ) => {
                self.is_convertible(direction, from_key, to_key)
                    && self.is_convertible(direction, from, to)
            }
            (TypeShape::Struct(from), TypeShape::Struct(to))
            | (TypeShape::Union(from), TypeShape::Union(to))
            | (TypeShape::Enumeration(from), TypeShape::Enumeration(to)) => self
                .find_counterpart(direction, from)
                .is_some_and(|counterpart| counterpart.name == *to),
            _ => false,
        }
    }

    #[must_use]
    pub fn resolve_kind(
        &self,
        direction: Direction,
        from: &TypeDeclaration,
        to: &TypeDeclaration,
    ) -> ConversionKind {
        if let Some(kind) = self
            .rules
            .find_rule_set(direction)
            .find_type_kind(&from.name)
        {
            return kind;
        }

        let (source, target) = (
            self.resolve_source(direction),
            self.resolve_target(direction),
        );
        let is_automatic = match (&from.kind, &to.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => self.is_convertible_fields(
                direction,
                (&from.name, &source.resolve_struct_fields(from)),
                (&to.name, &target.resolve_struct_fields(to)),
            ),
            (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                from_variants.iter().all(|variant| {
                    self.find_item_pair(direction, &from.name, variant, to_variants)
                        .is_some_and(|pair| {
                            self.is_convertible_payload(
                                direction,
                                (&from.name, variant),
                                (&to.name, pair),
                            )
                        })
                })
            }
            (TypeKind::Enumeration(from_members), TypeKind::Enumeration(to_members)) => {
                from_members.iter().all(|member| {
                    self.find_item_pair(direction, &from.name, member, to_members)
                        .is_some()
                })
            }
            _ => false,
        };

        if is_automatic {
            ConversionKind::Automatic
        } else {
            ConversionKind::Manual
        }
    }

    /// Each variant with the name of its union.
    #[must_use]
    pub fn is_convertible_payload(
        &self,
        direction: Direction,
        (from_union, from): (&str, &Variant),
        (to_union, to): (&str, &Variant),
    ) -> bool {
        let (source, target) = (
            self.resolve_source(direction),
            self.resolve_target(direction),
        );

        match (&from.payload, &to.payload) {
            (Payload::Unit, Payload::Unit) => true,
            (Payload::Value(from), Payload::Value(to)) => self.is_convertible(
                direction,
                &source.resolve_shape(from),
                &target.resolve_shape(to),
            ),
            (Payload::Fields(from_fields), Payload::Fields(to_fields)) => self
                .is_convertible_fields(
                    direction,
                    (
                        &format!("{from_union}.{}", from.name),
                        &from_fields.iter().collect::<Vec<_>>(),
                    ),
                    (
                        &format!("{to_union}.{}", to.name),
                        &to_fields.iter().collect::<Vec<_>>(),
                    ),
                ),
            _ => false,
        }
    }

    /// Each field list with the path of its struct or variant.
    #[must_use]
    pub fn is_convertible_fields(
        &self,
        direction: Direction,
        (from_path, from): (&str, &[&Field]),
        (to_path, to): (&str, &[&Field]),
    ) -> bool {
        let (source, target) = (
            self.resolve_source(direction),
            self.resolve_target(direction),
        );
        let rules = self.rules.find_rule_set(direction);
        let alignment = Self::pair_fields(direction, from, to);
        let is_omittable = |field: &&Field| field.optional || field.default.is_some();

        alignment.target_only.iter().all(|field| {
            is_omittable(field)
                || rules
                    .find_fill(&format!("{to_path}.{}", field.name))
                    .is_some_and(|fill| self.is_valid_fill(direction, fill, field, from))
        }) && alignment.source_only.iter().all(|field| {
            is_omittable(field) || rules.is_dropped(&format!("{from_path}.{}", field.name))
        }) && alignment.pairs.iter().all(|(from, to)| {
            from.optional == to.optional
                && from.flatten == to.flatten
                && self.is_convertible(
                    direction,
                    &source.resolve_shape(&from.ty),
                    &target.resolve_shape(&to.ty),
                )
        })
    }

    /// Same names and items in the same order, so either major decodes the other's encoding.
    #[must_use]
    pub fn is_identical(&self, older: &TypeShape<'_>, newer: &TypeShape<'_>) -> bool {
        self.is_identical_in(older, newer, &mut HashSet::new())
    }

    fn is_identical_in(
        &self,
        older: &TypeShape<'_>,
        newer: &TypeShape<'_>,
        trail: &mut HashSet<String>,
    ) -> bool {
        match (older, newer) {
            (TypeShape::List(older, _), TypeShape::List(newer, _))
            | (TypeShape::Nullable(older), TypeShape::Nullable(newer)) => {
                self.is_identical_in(older, newer, trail)
            }
            (
                TypeShape::Record {
                    key: older_key,
                    value: older,
                    ..
                },
                TypeShape::Record {
                    key: newer_key,
                    value: newer,
                    ..
                },
            ) => {
                self.is_identical_in(older_key, newer_key, trail)
                    && self.is_identical_in(older, newer, trail)
            }
            (TypeShape::Struct(older), TypeShape::Struct(newer))
            | (TypeShape::Union(older), TypeShape::Union(newer))
            | (TypeShape::Enumeration(older), TypeShape::Enumeration(newer)) => {
                if older != newer {
                    return false;
                }

                if !trail.insert((*older).to_owned()) {
                    return true;
                }

                match (
                    self.older.find_declaration(older),
                    self.newer.find_declaration(newer),
                ) {
                    (Some(older), Some(newer)) => {
                        self.is_identical_declaration(older, newer, trail)
                    }
                    _ => false,
                }
            }
            (older, newer) => self.is_convertible(Direction::Up, older, newer),
        }
    }

    fn is_identical_declaration(
        &self,
        older: &TypeDeclaration,
        newer: &TypeDeclaration,
        trail: &mut HashSet<String>,
    ) -> bool {
        match (&older.kind, &newer.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => self.is_identical_fields(
                &self.older.resolve_struct_fields(older),
                &self.newer.resolve_struct_fields(newer),
                trail,
            ),
            (TypeKind::Union(older), TypeKind::Union(newer)) => {
                older.len() == newer.len()
                    && older.iter().zip(newer).all(|(older, newer)| {
                        older.name == newer.name
                            && match (&older.payload, &newer.payload) {
                                (Payload::Unit, Payload::Unit) => true,
                                (Payload::Value(older), Payload::Value(newer)) => self
                                    .is_identical_in(
                                        &self.older.resolve_shape(older),
                                        &self.newer.resolve_shape(newer),
                                        trail,
                                    ),
                                (Payload::Fields(older), Payload::Fields(newer)) => self
                                    .is_identical_fields(
                                        &older.iter().collect::<Vec<_>>(),
                                        &newer.iter().collect::<Vec<_>>(),
                                        trail,
                                    ),
                                _ => false,
                            }
                    })
            }
            (TypeKind::Enumeration(older), TypeKind::Enumeration(newer)) => {
                older.len() == newer.len()
                    && Member::resolve_values(older)
                        .zip(Member::resolve_values(newer))
                        .all(|((older_value, older), (newer_value, newer))| {
                            older.name == newer.name && older_value == newer_value
                        })
            }
            _ => false,
        }
    }

    fn is_identical_fields(
        &self,
        older: &[&Field],
        newer: &[&Field],
        trail: &mut HashSet<String>,
    ) -> bool {
        older.len() == newer.len()
            && older.iter().zip(newer).all(|(older, newer)| {
                older.name == newer.name
                    && older.optional == newer.optional
                    && older.flatten == newer.flatten
                    && self.is_identical_in(
                        &self.older.resolve_shape(&older.ty),
                        &self.newer.resolve_shape(&newer.ty),
                        trail,
                    )
            })
    }
}
