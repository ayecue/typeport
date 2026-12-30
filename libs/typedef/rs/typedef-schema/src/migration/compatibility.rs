use std::collections::HashSet;

use super::{
    ConversionKind, Direction, EffectiveField, EffectiveFieldAlignment, FieldPartition,
    ManualStruct, NumericConversion, PayloadConversion, TypeMigration,
};
use crate::model::{
    Field, Member, Payload, Renamable, Schema, TypeDeclaration, TypeKind, TypeRef, TypeShape,
    Variant,
};

impl<'s> TypeMigration<'s> {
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
            (TypeShape::Number(from, _), TypeShape::Number(to, _)) => {
                NumericConversion::classify(*from, *to).is_some()
            }
            (TypeShape::List(from, _), TypeShape::List(to, _))
            | (TypeShape::Nullable(from), TypeShape::Nullable(to)) => {
                self.is_convertible(direction, from, to)
            }
            (TypeShape::Nullable(from), to) => self.is_convertible(direction, from, to),
            (from, TypeShape::Nullable(to)) => self.is_convertible(direction, from, to),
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
        let rules = self.rules.find_rule_set(direction);

        match (&from.kind, &to.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => {
                let to_fields = target.resolve_struct_fields(to);

                if to_fields
                    .iter()
                    .any(|f| rules.is_field_unavailable(&format!("{}.{}", to.name, f.name)))
                {
                    return ConversionKind::Unavailable;
                }

                if self.is_convertible_fields(
                    direction,
                    (&from.name, &source.resolve_struct_fields(from)),
                    (&to.name, &to_fields),
                ) {
                    ConversionKind::Automatic
                } else {
                    ConversionKind::Manual
                }
            }
            (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                let is_automatic = from_variants.iter().all(|variant| {
                    self.find_item_pair(direction, &from.name, variant, to_variants)
                        .is_some_and(|pair| {
                            self.resolve_payload_conversion(
                                direction,
                                (&from.name, variant),
                                (&to.name, pair),
                            )
                            .is_some()
                        })
                });

                if is_automatic {
                    ConversionKind::Automatic
                } else {
                    ConversionKind::Manual
                }
            }
            (TypeKind::Enumeration(from_members), TypeKind::Enumeration(to_members)) => {
                let is_automatic = from_members.iter().all(|member| {
                    self.find_item_pair(direction, &from.name, member, to_members)
                        .is_some()
                });

                if is_automatic {
                    ConversionKind::Automatic
                } else {
                    ConversionKind::Manual
                }
            }
            _ => ConversionKind::Manual,
        }
    }

    /// Resolves how a paired union variant's payload converts across majors.
    #[must_use]
    pub fn resolve_payload_conversion(
        &self,
        direction: Direction,
        (from_union, from): (&str, &Variant),
        (to_union, to): (&str, &Variant),
    ) -> Option<PayloadConversion> {
        let (source, target) = (
            self.resolve_source(direction),
            self.resolve_target(direction),
        );
        let from_path = format!("{from_union}.{}", from.name);
        let to_path = format!("{to_union}.{}", to.name);

        match (&from.payload, &to.payload) {
            (Payload::Unit, Payload::Unit) => Some(PayloadConversion::UnitToUnit),
            (Payload::Value(from_ty), Payload::Value(to_ty)) => self
                .is_convertible(
                    direction,
                    &source.resolve_shape(from_ty),
                    &target.resolve_shape(to_ty),
                )
                .then_some(PayloadConversion::ValueToValue),
            (Payload::Fields(from_fields), Payload::Fields(to_fields)) => self
                .is_convertible_fields(
                    direction,
                    (&from_path, &from_fields.iter().collect::<Vec<_>>()),
                    (&to_path, &to_fields.iter().collect::<Vec<_>>()),
                )
                .then_some(PayloadConversion::FieldsToFields),
            (Payload::Unit, Payload::Fields(to_fields)) => self
                .is_convertible_fields(
                    direction,
                    (&from_path, &[]),
                    (&to_path, &to_fields.iter().collect::<Vec<_>>()),
                )
                .then_some(PayloadConversion::UnitToFields),
            (Payload::Fields(from_fields), Payload::Unit) => self
                .is_convertible_fields(
                    direction,
                    (&from_path, &from_fields.iter().collect::<Vec<_>>()),
                    (&to_path, &[]),
                )
                .then_some(PayloadConversion::FieldsToUnit),
            (Payload::Value(from_ty), Payload::Fields(to_fields)) => {
                let from_shape = source.resolve_shape(from_ty);
                let rules = self.rules.find_rule_set(direction);
                let is_omittable = |f: &Field| {
                    f.optional
                        || f.default.is_some()
                        || rules.find_fill(&format!("{to_path}.{}", f.name)).is_some()
                        || rules.is_field_manual(&format!("{to_path}.{}", f.name))
                };
                let candidates: Vec<&Field> = to_fields
                    .iter()
                    .filter(|f| {
                        !f.flatten
                            && self.is_convertible(
                                direction,
                                &from_shape,
                                &target.resolve_shape(&f.ty),
                            )
                    })
                    .collect();
                let required_candidates: Vec<&Field> = candidates
                    .iter()
                    .copied()
                    .filter(|f| !is_omittable(f))
                    .collect();
                let chosen = if required_candidates.len() == 1 {
                    Some(required_candidates[0])
                } else if required_candidates.is_empty() && candidates.len() == 1 {
                    Some(candidates[0])
                } else {
                    None
                }?;
                let others_ok = to_fields
                    .iter()
                    .filter(|f| !std::ptr::eq(*f, chosen))
                    .all(is_omittable);

                others_ok.then(|| PayloadConversion::ValueToFields {
                    field_name: chosen.name.clone(),
                })
            }
            (Payload::Fields(from_fields), Payload::Value(to_ty)) => {
                let to_shape = target.resolve_shape(to_ty);
                let rules = self.rules.find_rule_set(direction);
                let is_droppable = |f: &Field| {
                    f.optional
                        || f.default.is_some()
                        || rules.is_dropped(&format!("{from_path}.{}", f.name))
                };
                let candidates: Vec<&Field> = from_fields
                    .iter()
                    .filter(|f| {
                        !f.flatten
                            && self.is_convertible(
                                direction,
                                &source.resolve_shape(&f.ty),
                                &to_shape,
                            )
                    })
                    .collect();
                let required_candidates: Vec<&Field> = candidates
                    .iter()
                    .copied()
                    .filter(|f| !is_droppable(f))
                    .collect();
                let chosen = if required_candidates.len() == 1 {
                    Some(required_candidates[0])
                } else if required_candidates.is_empty() && candidates.len() == 1 {
                    Some(candidates[0])
                } else {
                    None
                }?;
                let others_ok = from_fields
                    .iter()
                    .filter(|f| !std::ptr::eq(*f, chosen))
                    .all(is_droppable);

                others_ok.then(|| PayloadConversion::FieldsToValue {
                    field_name: chosen.name.clone(),
                })
            }
            (Payload::Unit, Payload::Value(_)) | (Payload::Value(_), Payload::Unit) => None,
        }
    }

    /// Each variant with the name of its union.
    #[must_use]
    pub fn is_convertible_payload(
        &self,
        direction: Direction,
        from: (&str, &Variant),
        to: (&str, &Variant),
    ) -> bool {
        self.resolve_payload_conversion(direction, from, to)
            .is_some()
    }

    pub fn expand_local_flatten(
        schema: &'s Schema,
        fields: &[&'s Field],
        prefix: &mut Vec<&'s Field>,
        out: &mut Vec<EffectiveField<'s>>,
    ) {
        for &field in fields {
            if field.flatten
                && let TypeRef::Declaration(name) = field.ty.non_null()
                && let Some(decl) = schema.find_declaration(name)
                && decl.origin.is_none()
                && matches!(decl.kind, TypeKind::Struct { .. })
            {
                prefix.push(field);

                let inner = schema.resolve_struct_fields(decl);

                Self::expand_local_flatten(schema, &inner, prefix, out);
                prefix.pop();
                continue;
            }

            out.push(EffectiveField {
                field,
                flatten_path: prefix.clone(),
            });
        }
    }

    /// Aligns fields belonging to `self.older` and `self.newer`, expanding local `flatten` structs when needed.
    #[must_use]
    pub fn align_schema_fields(
        &self,
        direction: Direction,
        from: &[&'s Field],
        to: &[&'s Field],
    ) -> EffectiveFieldAlignment<'s> {
        let (source, target) = (
            self.resolve_source(direction),
            self.resolve_target(direction),
        );
        let direct = Self::pair_fields(direction, from, to);
        let needs_expand = direct.source_only.iter().any(|f| f.flatten)
            || direct.target_only.iter().any(|f| f.flatten)
            || direct.pairs.iter().any(|(f, t)| f.flatten != t.flatten);

        if !needs_expand {
            return EffectiveFieldAlignment {
                pairs: direct
                    .pairs
                    .into_iter()
                    .map(|(f, t)| {
                        (
                            EffectiveField {
                                field: f,
                                flatten_path: Vec::new(),
                            },
                            EffectiveField {
                                field: t,
                                flatten_path: Vec::new(),
                            },
                        )
                    })
                    .collect(),
                target_only: direct
                    .target_only
                    .into_iter()
                    .map(|f| EffectiveField {
                        field: f,
                        flatten_path: Vec::new(),
                    })
                    .collect(),
                source_only: direct
                    .source_only
                    .into_iter()
                    .map(|f| EffectiveField {
                        field: f,
                        flatten_path: Vec::new(),
                    })
                    .collect(),
                expanded_flatten: false,
            };
        }

        let mut from_eff = Vec::new();
        let mut to_eff = Vec::new();

        Self::expand_local_flatten(source, from, &mut Vec::new(), &mut from_eff);
        Self::expand_local_flatten(target, to, &mut Vec::new(), &mut to_eff);

        let mut pairs = Vec::new();
        let mut source_only = Vec::new();
        let mut matched_to = vec![false; to_eff.len()];

        for ef in from_eff {
            let found = to_eff.iter().enumerate().find(|(i, et)| {
                !matched_to[*i]
                    && match direction {
                        Direction::Up => et.field.resolve_previous_name() == ef.field.name,
                        Direction::Down => et.field.name == ef.field.resolve_previous_name(),
                    }
            });

            if let Some((idx, et)) = found {
                matched_to[idx] = true;
                pairs.push((ef, et.clone()));
            } else {
                source_only.push(ef);
            }
        }

        let target_only = to_eff
            .into_iter()
            .enumerate()
            .filter_map(|(i, et)| (!matched_to[i]).then_some(et))
            .collect();

        EffectiveFieldAlignment {
            pairs,
            target_only,
            source_only,
            expanded_flatten: true,
        }
    }

    /// `to` must not be expanded: a rule path refers to a flattened field, not to its properties.
    #[must_use]
    pub fn partition_target_fields<'f>(
        &self,
        direction: Direction,
        to_path: &str,
        to: &[&'f Field],
    ) -> FieldPartition<'f>
    where
        's: 'f,
    {
        let target = self.resolve_target(direction);
        let rules = self.rules.find_rule_set(direction);
        let mut target_partition = FieldPartition::default();

        for &field in to {
            let declaration = match &field.ty {
                TypeRef::Declaration(name) if field.flatten => target
                    .find_declaration(name)
                    .filter(|declaration| matches!(declaration.kind, TypeKind::Struct { .. })),
                _ => None,
            };
            let Some(declaration) = declaration else {
                target_partition.fields.push(field);
                continue;
            };
            let properties = target.resolve_struct_properties(declaration);

            if rules.is_field_manual(&format!("{to_path}.{}", field.name)) {
                target_partition.manual_structs.push(ManualStruct {
                    field,
                    declaration,
                    properties,
                });
            } else {
                target_partition.fields.extend(properties);
            }
        }

        target_partition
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
        let direct = Self::pair_fields(direction, from, to);
        let needs_expand = direct.source_only.iter().any(|f| f.flatten)
            || direct.target_only.iter().any(|f| f.flatten)
            || direct.pairs.iter().any(|(f, t)| f.flatten != t.flatten);

        let is_omittable = |field: &Field| field.optional || field.default.is_some();

        let check_target_only = |field: &Field, source_fields: &[&Field]| {
            let path = format!("{to_path}.{}", field.name);

            if rules.is_field_unavailable(&path) {
                return false;
            }

            is_omittable(field)
                || rules.is_field_manual(&path)
                || rules
                    .find_fill(&path)
                    .is_some_and(|fill| self.is_valid_fill(direction, fill, field, source_fields))
        };

        let check_source_only = |field: &Field| {
            is_omittable(field) || rules.is_dropped(&format!("{from_path}.{}", field.name))
        };

        let check_pair = |from_field: &Field, to_field: &Field| {
            let path = format!("{to_path}.{}", to_field.name);

            if rules.is_field_unavailable(&path) {
                return false;
            }

            if rules.is_field_manual(&path) {
                return true;
            }

            from_field.flatten == to_field.flatten
                && self.is_convertible(
                    direction,
                    &source.resolve_shape(from_field.ty.non_null()),
                    &target.resolve_shape(to_field.ty.non_null()),
                )
        };

        if !needs_expand {
            return direct
                .target_only
                .iter()
                .all(|f| check_target_only(f, from))
                && direct.source_only.iter().all(|f| check_source_only(f))
                && direct.pairs.iter().all(|(f, t)| check_pair(f, t));
        }

        // Expand local flatten fields into owned temporary vectors.
        let mut from_expanded = Vec::new();
        let mut to_expanded = Vec::new();

        Self::collect_expanded_fields(source, from, &mut from_expanded);
        Self::collect_expanded_fields(target, to, &mut to_expanded);

        let expanded_from_refs: Vec<&Field> = from_expanded.iter().collect();
        let expanded_to_refs: Vec<&Field> = to_expanded.iter().collect();
        let alignment = Self::pair_fields(direction, &expanded_from_refs, &expanded_to_refs);
        let manual_structs = self
            .partition_target_fields(direction, to_path, to)
            .manual_structs;
        let is_manual = |field: &Field| {
            manual_structs
                .iter()
                .flat_map(|manual_struct| &manual_struct.properties)
                .any(|property| property.name == field.name)
        };

        alignment
            .target_only
            .iter()
            .all(|f| is_manual(f) || check_target_only(f, &expanded_from_refs))
            && alignment.source_only.iter().all(|f| check_source_only(f))
            && alignment
                .pairs
                .iter()
                .all(|(f, t)| is_manual(t) || check_pair(f, t))
    }

    fn collect_expanded_fields(schema: &Schema, fields: &[&Field], out: &mut Vec<Field>) {
        for &field in fields {
            if field.flatten
                && let TypeRef::Declaration(name) = field.ty.non_null()
                && let Some(decl) = schema.find_declaration(name)
                && decl.origin.is_none()
                && matches!(decl.kind, TypeKind::Struct { .. })
            {
                let inner = schema.resolve_struct_fields(decl);

                Self::collect_expanded_fields(schema, &inner, out);
                continue;
            }

            out.push(field.clone());
        }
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
            (TypeShape::Bool, TypeShape::Bool) | (TypeShape::Char, TypeShape::Char) => true,
            (
                TypeShape::String(old_encoding, old_req),
                TypeShape::String(new_encoding, new_req),
            ) => old_encoding == new_encoding && old_req.length == new_req.length,
            (TypeShape::Bytes(old_len), TypeShape::Bytes(new_len)) => old_len == new_len,
            (TypeShape::Number(old_kind, old_bounds), TypeShape::Number(new_kind, new_bounds)) => {
                old_kind == new_kind
                    && crate::Schema::resolve_bounds(*old_kind, old_bounds).ok()
                        == crate::Schema::resolve_bounds(*new_kind, new_bounds).ok()
            }
            (TypeShape::List(older, old_len), TypeShape::List(newer, new_len)) => {
                old_len == new_len && self.is_identical_in(older, newer, trail)
            }
            (TypeShape::Nullable(older), TypeShape::Nullable(newer)) => {
                self.is_identical_in(older, newer, trail)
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
                    && self.is_identical_in(older_key, newer_key, trail)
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
            _ => false,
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
