use oxc_ast::ast::{BinaryOperator, Expression};
use typedef_schema::{Direction, Field, FillSource, Literal, TypeMigration, TypeShape};

use super::{ARRAY, ENTRY, ITEM, MAP, OBJECT, REJECT_VALUE, TsMigrationBuilder};
use crate::type_mapper::names::TsName;

impl<'a> TsMigrationBuilder<'_, 'a> {
    #[must_use]
    pub fn convert(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        value: &dyn Fn() -> Expression<'a>,
    ) -> Expression<'a> {
        let ts = self.ts;

        if !Self::contains_declared_type(from) {
            return value();
        }

        match (from, to) {
            (TypeShape::List(from, _), TypeShape::List(to, _)) => ts.create_method_call(
                value(),
                "map",
                vec![ts.create_arrow(
                    ITEM,
                    self.convert(direction, from, to, &|| ts.create_id(ITEM)),
                )],
            ),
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
                let entry = |index: u32| {
                    ts.create_index(ts.create_id(ENTRY), ts.create_number_literal(index))
                };
                let entry_array = ts.create_array_literal(vec![
                    self.convert(direction, from_key, to_key, &|| entry(0)),
                    self.convert(direction, from, to, &|| entry(1)),
                ]);

                if matches!(**from_key, TypeShape::String(..)) {
                    return ts.create_method_call(
                        ts.create_id(OBJECT),
                        "fromEntries",
                        vec![ts.create_method_call(
                            ts.create_method_call(ts.create_id(OBJECT), "entries", vec![value()]),
                            "map",
                            vec![ts.create_arrow(ENTRY, entry_array)],
                        )],
                    );
                }

                ts.create_new(
                    ts.create_id(MAP),
                    vec![ts.create_method_call(
                        ts.create_method_call(ts.create_id(ARRAY), "from", vec![value()]),
                        "map",
                        vec![ts.create_arrow(ENTRY, entry_array)],
                    )],
                )
            }
            (TypeShape::Nullable(from), TypeShape::Nullable(to)) => ts.create_conditional(
                ts.create_binary(
                    value(),
                    BinaryOperator::StrictEquality,
                    ts.create_null_literal(),
                ),
                ts.create_null_literal(),
                self.convert(direction, from, to, value),
            ),
            (from, to) => {
                let ((Direction::Up, _, Some(newer)) | (Direction::Down, Some(newer), _)) =
                    (direction, from.declared_name(), to.declared_name())
                else {
                    unreachable!("a convertible declared type converts to a declared type");
                };

                ts.create_method_call(
                    ts.create_this(),
                    &Self::to_method_name(direction, newer),
                    vec![value()],
                )
            }
        }
    }

    /// `to_path` is the path of the target struct or variant, which fill rules name.
    #[must_use]
    pub fn convert_properties(
        &self,
        direction: Direction,
        from: &[&Field],
        (to_path, to): (&str, &[&Field]),
        source: &str,
    ) -> Vec<(String, Expression<'a>)> {
        let alignment = TypeMigration::pair_fields(direction, from, to);
        let rules = self.migration.rules().find_rule_set(direction);
        let pairs = alignment.pairs.iter().map(|(from, to)| {
            (
                to.name.to_property_name(),
                self.convert_property(direction, from, to, source),
            )
        });
        let fills = alignment.target_only.iter().filter_map(|field| {
            let fill = rules.find_fill(&format!("{to_path}.{}", field.name))?;

            Some((
                field.name.to_property_name(),
                self.generate_fill(direction, fill, field, from, source),
            ))
        });

        pairs.chain(fills).collect()
    }

    fn convert_property(
        &self,
        direction: Direction,
        from: &Field,
        to: &Field,
        source: &str,
    ) -> Expression<'a> {
        let ts = self.ts;
        let (source_schema, target_schema) = (
            self.migration.resolve_source(direction),
            self.migration.resolve_target(direction),
        );
        let path = format!("{source}.{}", from.name.to_property_name());
        let access = || ts.create_path(&path);
        let (from_shape, to_shape) = (
            source_schema.resolve_shape(&from.ty),
            target_schema.resolve_shape(&to.ty),
        );

        if from.optional && Self::contains_declared_type(&from_shape) {
            ts.create_conditional(
                ts.create_binary(
                    access(),
                    BinaryOperator::StrictEquality,
                    ts.create_undefined_literal(),
                ),
                ts.create_undefined_literal(),
                self.convert(direction, &from_shape, &to_shape, &access),
            )
        } else {
            self.convert(direction, &from_shape, &to_shape, &access)
        }
    }

    fn generate_fill(
        &self,
        direction: Direction,
        fill: &FillSource,
        field: &Field,
        from: &[&Field],
        source: &str,
    ) -> Expression<'a> {
        let ts = self.ts;
        let (source_schema, target_schema) = (
            self.migration.resolve_source(direction),
            self.migration.resolve_target(direction),
        );
        let shape = target_schema.resolve_shape(&field.ty);
        let map_literal = |literal: &Literal| {
            let value = target_schema
                .resolve_value(literal, &field.ty)
                .expect("a fill literal is a value of the field's type");

            self.resolve_target_types(direction)
                .map_value(&value, &shape)
        };
        let find_source = |name: &str| {
            from.iter()
                .copied()
                .find(|source_field| source_field.name == name)
                .expect("a fill reads a field of the source struct")
        };

        match fill {
            FillSource::Constant(literal) => map_literal(literal),
            FillSource::Copy(name) => {
                self.convert_property(direction, find_source(name), field, source)
            }
            FillSource::Map {
                field: name,
                values,
            } => {
                let source_field = find_source(name);
                let path = format!("{source}.{}", source_field.name.to_property_name());
                let source_shape = source_schema.resolve_shape(&source_field.ty);
                let source_types = self.resolve_source_types(direction);
                let fallback = {
                    self.is_reject_used.set(true);

                    ts.create_method_call(
                        ts.create_this(),
                        REJECT_VALUE,
                        vec![ts.create_string_literal(&format!(
                            "`{name}` has a value that maps to no `{}`",
                            field.name
                        ))],
                    )
                };

                values
                    .iter()
                    .rev()
                    .fold(fallback, |alternate, (from_literal, to_literal)| {
                        let pattern = source_schema
                            .resolve_value(from_literal, &source_field.ty)
                            .expect("a mapped value is a value of the source field's type");

                        ts.create_conditional(
                            ts.create_binary(
                                ts.create_path(&path),
                                BinaryOperator::StrictEquality,
                                source_types.map_value(&pattern, &source_shape),
                            ),
                            map_literal(to_literal),
                            alternate,
                        )
                    })
            }
        }
    }

    #[must_use]
    pub fn construct(
        &self,
        class_name: &str,
        has_properties: bool,
        properties: Vec<(String, Expression<'a>)>,
    ) -> Expression<'a> {
        let ts = self.ts;

        if !has_properties {
            return ts.create_new(ts.create_path(class_name), Vec::new());
        }

        let (names, values): (Vec<String>, Vec<Expression<'a>>) = properties.into_iter().unzip();
        let properties = names.iter().map(String::as_str).zip(values).collect();

        ts.create_new(
            ts.create_path(class_name),
            vec![ts.create_object(properties)],
        )
    }

    fn contains_declared_type(shape: &TypeShape<'_>) -> bool {
        match shape {
            TypeShape::List(item, _) | TypeShape::Nullable(item) => {
                Self::contains_declared_type(item)
            }
            TypeShape::Record { key, value, .. } => {
                Self::contains_declared_type(key) || Self::contains_declared_type(value)
            }
            TypeShape::Struct(_) | TypeShape::Union(_) | TypeShape::Enumeration(_) => true,
            _ => false,
        }
    }
}
