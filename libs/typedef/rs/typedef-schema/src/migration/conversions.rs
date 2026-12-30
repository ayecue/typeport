use std::collections::{BTreeMap, VecDeque};

use super::{ConversionKind, Direction, PayloadConversion, TypeConversion, TypeMigration};
use crate::model::{Field, Payload, TypeDeclaration, TypeKind, TypeShape};

impl<'s> TypeMigration<'s> {
    #[must_use]
    pub fn resolve_conversions<'r>(
        &self,
        direction: Direction,
        roots: impl IntoIterator<Item = (&'r TypeShape<'r>, &'r TypeShape<'r>)>,
    ) -> Vec<TypeConversion<'s>> {
        let mut queue = VecDeque::new();

        for (from, to) in roots {
            Self::collect_type_pairs(from, to, &mut queue);
        }

        let mut conversions = BTreeMap::new();

        while let Some((from, to)) = queue.pop_front() {
            if conversions.contains_key(&from) {
                continue;
            }

            let Some(counterpart) = self.find_counterpart(direction, &from) else {
                continue;
            };

            if counterpart.name != to {
                continue;
            }

            let declaration = self
                .resolve_source(direction)
                .find_declaration(&from)
                .expect("the source schema declares a type with a counterpart");
            let kind = self.resolve_kind(direction, declaration, counterpart);

            if kind == ConversionKind::Automatic {
                self.collect_contents(direction, declaration, counterpart, &mut queue);
            }

            conversions.insert(
                from,
                TypeConversion {
                    direction,
                    from: declaration,
                    to: counterpart,
                    kind,
                },
            );
        }

        let mut conversions: Vec<_> = conversions.into_values().collect();

        conversions.sort_by(|left, right| left.newer().name.cmp(&right.newer().name));

        conversions
    }

    #[must_use]
    pub fn resolve_all_conversions(&self, direction: Direction) -> Vec<TypeConversion<'s>> {
        let shapes: Vec<_> = self
            .resolve_source(direction)
            .types()
            .iter()
            .filter_map(|declaration| {
                let counterpart = self.find_counterpart(direction, &declaration.name)?;

                Some((
                    Self::to_declared_shape(declaration),
                    Self::to_declared_shape(counterpart),
                ))
            })
            .collect();

        self.resolve_conversions(direction, shapes.iter().map(|(from, to)| (from, to)))
    }

    fn to_declared_shape(declaration: &TypeDeclaration) -> TypeShape<'_> {
        match declaration.kind {
            TypeKind::Struct { .. } => TypeShape::Struct(&declaration.name),
            TypeKind::Union(_) => TypeShape::Union(&declaration.name),
            TypeKind::Enumeration(_) => TypeShape::Enumeration(&declaration.name),
        }
    }

    fn collect_type_pairs(
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        queue: &mut VecDeque<(String, String)>,
    ) {
        match (from, to) {
            (TypeShape::List(from, _), TypeShape::List(to, _))
            | (TypeShape::Nullable(from), TypeShape::Nullable(to)) => {
                Self::collect_type_pairs(from, to, queue);
            }
            (TypeShape::Nullable(from), to) => Self::collect_type_pairs(from, to, queue),
            (from, TypeShape::Nullable(to)) => Self::collect_type_pairs(from, to, queue),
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
                Self::collect_type_pairs(from_key, to_key, queue);
                Self::collect_type_pairs(from, to, queue);
            }
            (from, to) => {
                if let (Some(from), Some(to)) = (from.declared_name(), to.declared_name()) {
                    queue.push_back((from.to_owned(), to.to_owned()));
                }
            }
        }
    }

    fn collect_contents(
        &self,
        direction: Direction,
        from: &TypeDeclaration,
        to: &TypeDeclaration,
        queue: &mut VecDeque<(String, String)>,
    ) {
        let (source, target) = (
            self.resolve_source(direction),
            self.resolve_target(direction),
        );

        match (&from.kind, &to.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => self.collect_field_pairs(
                direction,
                &from.name,
                &source.resolve_struct_fields(from),
                &to.name,
                &target.resolve_struct_fields(to),
                queue,
            ),
            (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                for variant in from_variants {
                    let Some(pair) =
                        self.find_item_pair(direction, &from.name, variant, to_variants)
                    else {
                        continue;
                    };

                    match self.resolve_payload_conversion(
                        direction,
                        (&from.name, variant),
                        (&to.name, pair),
                    ) {
                        Some(PayloadConversion::ValueToValue) => {
                            if let (Payload::Value(f), Payload::Value(t)) =
                                (&variant.payload, &pair.payload)
                            {
                                Self::collect_type_pairs(
                                    &source.resolve_shape(f),
                                    &target.resolve_shape(t),
                                    queue,
                                );
                            }
                        }
                        Some(PayloadConversion::FieldsToFields) => {
                            if let (Payload::Fields(f), Payload::Fields(t)) =
                                (&variant.payload, &pair.payload)
                            {
                                self.collect_field_pairs(
                                    direction,
                                    &format!("{}.{}", from.name, variant.name),
                                    &f.iter().collect::<Vec<_>>(),
                                    &format!("{}.{}", to.name, pair.name),
                                    &t.iter().collect::<Vec<_>>(),
                                    queue,
                                );
                            }
                        }
                        Some(PayloadConversion::ValueToFields { field_name }) => {
                            if let (Payload::Value(f), Payload::Fields(t)) =
                                (&variant.payload, &pair.payload)
                                && let Some(tf) = t.iter().find(|field| field.name == field_name)
                            {
                                Self::collect_type_pairs(
                                    &source.resolve_shape(f),
                                    &target.resolve_shape(&tf.ty),
                                    queue,
                                );
                            }
                        }
                        Some(PayloadConversion::FieldsToValue { field_name }) => {
                            if let (Payload::Fields(f), Payload::Value(t)) =
                                (&variant.payload, &pair.payload)
                                && let Some(sf) = f.iter().find(|field| field.name == field_name)
                            {
                                Self::collect_type_pairs(
                                    &source.resolve_shape(&sf.ty),
                                    &target.resolve_shape(t),
                                    queue,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn collect_field_pairs(
        &self,
        direction: Direction,
        _from_path: &str,
        from: &[&Field],
        to_path: &str,
        to: &[&Field],
        queue: &mut VecDeque<(String, String)>,
    ) {
        let (source, target) = (
            self.resolve_source(direction),
            self.resolve_target(direction),
        );
        let rules = self.rules.find_rule_set(direction);
        let alignment = self.align_schema_fields(direction, from, to);

        for (from_eff, to_eff) in alignment.pairs {
            if rules.is_field_manual(&format!("{to_path}.{}", to_eff.top_field().name)) {
                continue;
            }

            Self::collect_type_pairs(
                &source.resolve_shape(&from_eff.field.ty),
                &target.resolve_shape(&to_eff.field.ty),
                queue,
            );
        }
    }
}
