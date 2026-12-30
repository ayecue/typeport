use oxc_ast::ast::{BinaryOperator, Expression, Statement};
use typedef_schema::{
    Direction, Field, FillSource, Literal, ManualStruct, Name, NumberKind, NumericConversion,
    PresenceConversion, PresenceKind, TypeMigration, TypeShape,
};

use super::{
    ARRAY, BIGINT, ENTRY, ITEM, MAP, NARROW_BIGINT, NARROW_BIGINT_TO_NUMBER, NARROW_NUMBER,
    NARROW_NUMBER_TO_BIGINT, OBJECT, REJECT_VALUE, TsMigrationBuilder,
};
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

        if !Self::needs_conversion(from, to) {
            return value();
        }

        match (from, to) {
            (TypeShape::Number(from_kind, _), TypeShape::Number(to_kind, _)) => {
                self.convert_number(*from_kind, *to_kind, value())
            }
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
            (TypeShape::Nullable(from), to) => {
                self.is_reject_used.set(true);

                ts.create_conditional(
                    ts.create_binary(
                        value(),
                        BinaryOperator::StrictEquality,
                        ts.create_null_literal(),
                    ),
                    ts.create_method_call(
                        ts.create_this(),
                        REJECT_VALUE,
                        vec![ts.create_string_literal("missing required value")],
                    ),
                    self.convert(direction, from, to, value),
                )
            }
            (from, TypeShape::Nullable(to)) => self.convert(direction, from, to, value),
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

    fn convert_number(
        &self,
        from: NumberKind,
        to: NumberKind,
        value: Expression<'a>,
    ) -> Expression<'a> {
        let ts = self.ts;
        let from_bigint = from.is_64_bit_integer();
        let to_bigint = to.is_64_bit_integer();

        match NumericConversion::classify(from, to) {
            Some(NumericConversion::Identity) => value,
            Some(NumericConversion::Widen) => match (from_bigint, to_bigint) {
                (false, true) => ts.create_call(ts.create_id(BIGINT), vec![value]),
                _ => value,
            },
            Some(NumericConversion::CheckedNarrow) => {
                let (min, max) = Self::integer_bounds(to);

                match (from_bigint, to_bigint) {
                    (false, false) => {
                        self.is_narrow_number_used.set(true);

                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "non-64-bit integer bounds are exact JS numbers"
                        )]
                        ts.create_method_call(
                            ts.create_this(),
                            NARROW_NUMBER,
                            vec![
                                value,
                                ts.create_number_literal(min as f64),
                                ts.create_number_literal(max as f64),
                            ],
                        )
                    }
                    (false, true) => {
                        self.is_narrow_number_to_bigint_used.set(true);

                        ts.create_method_call(
                            ts.create_this(),
                            NARROW_NUMBER_TO_BIGINT,
                            vec![value, ts.create_number_literal(0.0)],
                        )
                    }
                    (true, true) => {
                        self.is_narrow_bigint_used.set(true);

                        ts.create_method_call(
                            ts.create_this(),
                            NARROW_BIGINT,
                            vec![
                                value,
                                ts.create_bigint_literal(min),
                                ts.create_bigint_literal(max),
                            ],
                        )
                    }
                    (true, false) => {
                        self.is_narrow_bigint_to_number_used.set(true);

                        ts.create_method_call(
                            ts.create_this(),
                            NARROW_BIGINT_TO_NUMBER,
                            vec![
                                value,
                                ts.create_bigint_literal(min),
                                ts.create_bigint_literal(max),
                            ],
                        )
                    }
                }
            }
            None => unreachable!("only convertible numeric kinds reach codegen"),
        }
    }

    fn integer_bounds(kind: NumberKind) -> (i128, i128) {
        match kind {
            NumberKind::U8 => (0, i128::from(u8::MAX)),
            NumberKind::U16 => (0, i128::from(u16::MAX)),
            NumberKind::U32 | NumberKind::Fixed32 => (0, i128::from(u32::MAX)),
            NumberKind::U64 | NumberKind::Fixed64 => (0, i128::from(u64::MAX)),
            NumberKind::I8 => (i128::from(i8::MIN), i128::from(i8::MAX)),
            NumberKind::I16 => (i128::from(i16::MIN), i128::from(i16::MAX)),
            NumberKind::I32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
            NumberKind::I64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
            NumberKind::F32 | NumberKind::F64 => {
                unreachable!("floats do not use checked integer narrowing")
            }
        }
    }

    #[must_use]
    pub fn collect_manual_fields<'f>(
        &self,
        direction: Direction,
        to_path: &str,
        to: &[&'f Field],
    ) -> Vec<&'f Field> {
        let rules = self.migration.rules().find_rule_set(direction);

        to.iter()
            .copied()
            .filter(|field| rules.is_field_manual(&format!("{to_path}.{}", field.name)))
            .collect()
    }

    /// `to_path` is the path of the target struct or variant, which fill/manual rules name.
    #[must_use]
    pub fn convert_properties(
        &self,
        direction: Direction,
        from: &[&Field],
        (to_path, to): (&str, &[&Field]),
        source: &str,
    ) -> Vec<(String, Expression<'a>)> {
        self.convert_properties_with_hook_path(direction, from, (to_path, to_path, to), source)
    }

    #[must_use]
    pub fn convert_properties_with_hook_path(
        &self,
        direction: Direction,
        from: &[&Field],
        (to_path, hook_path, to): (&str, &str, &[&Field]),
        source: &str,
    ) -> Vec<(String, Expression<'a>)> {
        let ts = self.ts;
        let alignment = TypeMigration::pair_fields(direction, from, to);
        let rules = self.migration.rules().find_rule_set(direction);
        let pairs = alignment.pairs.iter().map(|(from_field, to_field)| {
            let prop_name = to_field.name.to_property_name();

            if rules.is_field_manual(&format!("{to_path}.{}", to_field.name)) {
                let hook = Self::to_field_method_name(direction, hook_path, &to_field.name);

                return (
                    prop_name,
                    ts.create_method_call(ts.create_this(), &hook, vec![ts.create_id(source)]),
                );
            }

            (
                prop_name,
                self.convert_property(direction, from_field, to_field, source),
            )
        });
        let target_only = alignment.target_only.iter().filter_map(|field| {
            let field_path = format!("{to_path}.{}", field.name);

            if rules.is_field_manual(&field_path) {
                let hook = Self::to_field_method_name(direction, hook_path, &field.name);

                return Some((
                    field.name.to_property_name(),
                    ts.create_method_call(ts.create_this(), &hook, vec![ts.create_id(source)]),
                ));
            }

            let fill = rules.find_fill(&field_path)?;

            Some((
                field.name.to_property_name(),
                self.generate_fill(direction, fill, field, from, source),
            ))
        });

        pairs.chain(target_only).collect()
    }

    /// Stores each method result in a constant, so that reading several properties calls the method once.
    #[must_use]
    pub fn bind_manual_structs(
        &self,
        direction: Direction,
        hook_path: &str,
        manual_structs: &[ManualStruct<'_>],
        source: &str,
    ) -> Vec<Statement<'a>> {
        let ts = self.ts;

        manual_structs
            .iter()
            .map(|manual_struct| {
                let hook =
                    Self::to_field_method_name(direction, hook_path, &manual_struct.field.name);

                ts.create_const(
                    &Self::to_variable_name(manual_struct.field),
                    None,
                    ts.create_method_call(ts.create_this(), &hook, vec![ts.create_id(source)]),
                )
            })
            .collect()
    }

    #[must_use]
    pub fn read_manual_struct_properties(
        &self,
        manual_structs: &[ManualStruct<'_>],
    ) -> Vec<(String, Expression<'a>)> {
        manual_structs
            .iter()
            .flat_map(|manual_struct| {
                let variable = Self::to_variable_name(manual_struct.field);

                manual_struct.properties.iter().map(move |property| {
                    let name = property.name.to_property_name();
                    let path = format!("{variable}.{name}");

                    (name, self.ts.create_path(&path))
                })
            })
            .collect()
    }

    fn to_variable_name(field: &Field) -> String {
        format!("{}Fields", Name::from_snake(&field.name).to_camel())
    }

    /// The constructor of a TypeScript message doesn't apply schema defaults.
    #[must_use]
    pub fn generate_default_properties(
        &self,
        direction: Direction,
        from: &[&Field],
        (to_path, to): (&str, &[&Field]),
    ) -> Vec<(String, Expression<'a>)> {
        let rules = self.migration.rules().find_rule_set(direction);
        let target = self.migration.resolve_target(direction);

        TypeMigration::pair_fields(direction, from, to)
            .target_only
            .iter()
            .filter(|field| {
                let path = format!("{to_path}.{}", field.name);

                !rules.is_field_manual(&path) && rules.find_fill(&path).is_none()
            })
            .filter_map(|field| {
                let default = target.resolve_default(field)?;
                let shape = target.resolve_shape(field.ty.non_null());

                Some((
                    field.name.to_property_name(),
                    self.resolve_target_types(direction)
                        .map_value(&default, &shape),
                ))
            })
            .collect()
    }

    pub(crate) fn convert_property(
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
        let from_inner = source_schema.resolve_shape(from.ty.non_null());
        let to_inner = target_schema.resolve_shape(to.ty.non_null());
        let from_presence = PresenceKind::of(from);
        let to_presence = PresenceKind::of(to);
        let needs = Self::needs_conversion(&from_inner, &to_inner);

        let is_undef = || {
            ts.create_binary(
                access(),
                BinaryOperator::StrictEquality,
                ts.create_undefined_literal(),
            )
        };
        let is_null = || {
            ts.create_binary(
                access(),
                BinaryOperator::StrictEquality,
                ts.create_null_literal(),
            )
        };
        let is_absent = || ts.create_or(is_undef(), is_null());
        let convert_inner = || self.convert(direction, &from_inner, &to_inner, &access);

        match PresenceConversion::classify(from_presence, to_presence) {
            PresenceConversion::Same => match from_presence {
                PresenceKind::Required => convert_inner(),
                PresenceKind::Optional => {
                    if needs {
                        ts.create_conditional(
                            is_undef(),
                            ts.create_undefined_literal(),
                            convert_inner(),
                        )
                    } else {
                        access()
                    }
                }
                PresenceKind::Nullable => {
                    if needs {
                        ts.create_conditional(is_null(), ts.create_null_literal(), convert_inner())
                    } else {
                        access()
                    }
                }
                PresenceKind::OptionalNullable => {
                    if needs {
                        ts.create_conditional(
                            is_undef(),
                            ts.create_undefined_literal(),
                            ts.create_conditional(
                                is_null(),
                                ts.create_null_literal(),
                                convert_inner(),
                            ),
                        )
                    } else {
                        access()
                    }
                }
            },
            PresenceConversion::Widen => match from_presence {
                PresenceKind::Required => convert_inner(),
                PresenceKind::Optional => {
                    if needs {
                        ts.create_conditional(
                            is_undef(),
                            ts.create_undefined_literal(),
                            convert_inner(),
                        )
                    } else {
                        access()
                    }
                }
                PresenceKind::Nullable => {
                    if needs {
                        ts.create_conditional(is_null(), ts.create_null_literal(), convert_inner())
                    } else {
                        access()
                    }
                }
                PresenceKind::OptionalNullable => access(),
            },
            PresenceConversion::SwapOptionalNullable => match from_presence {
                PresenceKind::Optional => {
                    ts.create_conditional(is_undef(), ts.create_null_literal(), convert_inner())
                }
                PresenceKind::Nullable => {
                    ts.create_conditional(is_null(), ts.create_undefined_literal(), convert_inner())
                }
                _ => unreachable!("swap only covers Optional <-> Nullable"),
            },
            PresenceConversion::FlattenOptionalNullable => match to_presence {
                PresenceKind::Optional => ts.create_conditional(
                    is_absent(),
                    ts.create_undefined_literal(),
                    convert_inner(),
                ),
                PresenceKind::Nullable => {
                    ts.create_conditional(is_absent(), ts.create_null_literal(), convert_inner())
                }
                _ => unreachable!("flatten only targets Optional or Nullable"),
            },
            PresenceConversion::NarrowToRequired => {
                let test = match from_presence {
                    PresenceKind::Optional => is_undef(),
                    PresenceKind::Nullable => is_null(),
                    PresenceKind::OptionalNullable => is_absent(),
                    PresenceKind::Required => unreachable!(),
                };
                let fallback = match target_schema.resolve_default(to) {
                    Some(default) => self
                        .resolve_target_types(direction)
                        .map_value(&default, &to_inner),
                    None => {
                        self.is_reject_used.set(true);

                        ts.create_method_call(
                            ts.create_this(),
                            REJECT_VALUE,
                            vec![ts.create_string_literal(&format!(
                                "missing required field `{}`",
                                to.name
                            ))],
                        )
                    }
                };

                ts.create_conditional(test, fallback, convert_inner())
            }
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

    pub(crate) fn needs_conversion(from: &TypeShape<'_>, to: &TypeShape<'_>) -> bool {
        match (from, to) {
            (TypeShape::Number(a, _), TypeShape::Number(b, _)) => a != b,
            (TypeShape::List(a, _), TypeShape::List(b, _))
            | (TypeShape::Nullable(a), TypeShape::Nullable(b)) => Self::needs_conversion(a, b),
            (TypeShape::Nullable(_), _)
            | (_, TypeShape::Nullable(_))
            | (TypeShape::Struct(_), TypeShape::Struct(_))
            | (TypeShape::Union(_), TypeShape::Union(_))
            | (TypeShape::Enumeration(_), TypeShape::Enumeration(_)) => true,
            (
                TypeShape::Record {
                    key: ak, value: av, ..
                },
                TypeShape::Record {
                    key: bk, value: bv, ..
                },
            ) => Self::needs_conversion(ak, bk) || Self::needs_conversion(av, bv),
            _ => false,
        }
    }
}
