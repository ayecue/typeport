use typedef_schema::{
    Direction, Field, FillSource, Literal, ManualStruct, Name, NumberKind, NumericConversion,
    PresenceConversion, PresenceKind, Schema, TypeMigration, TypeShape, Value,
};

use super::{CsMigrationBuilder, MIGRATION_EXCEPTION, OPTIONAL_TYPE};
use crate::syntax::text::{CsFieldName, CsFloat, CsNumber, CsText};

impl CsMigrationBuilder<'_> {
    #[must_use]
    pub fn convert(
        &self,
        direction: Direction,
        from: &TypeShape<'_>,
        to: &TypeShape<'_>,
        value: &str,
    ) -> String {
        if !Self::needs_conversion(from, to) {
            return value.to_owned();
        }

        let target_alias = self.resolve_target_alias(direction);

        match (from, to) {
            (TypeShape::Number(from_kind, _), TypeShape::Number(to_kind, _)) => {
                Self::convert_number(*from_kind, *to_kind, value)
            }
            (TypeShape::List(from_item, _), TypeShape::List(to_item, _)) => {
                let converted_item = self.convert(direction, from_item, to_item, "item");

                format!(
                    "global::System.Linq.Enumerable.ToArray(global::System.Linq.Enumerable.Select({value}, item => {converted_item}))"
                )
            }
            (
                TypeShape::Record {
                    key: from_key,
                    value: from_val,
                    ..
                },
                TypeShape::Record {
                    key: to_key,
                    value: to_val,
                    ..
                },
            ) => {
                let converted_key = self.convert(direction, from_key, to_key, "entry.Key");
                let converted_val = self.convert(direction, from_val, to_val, "entry.Value");

                format!(
                    "global::System.Linq.Enumerable.ToDictionary({value}, entry => {converted_key}, entry => {converted_val})"
                )
            }
            (TypeShape::Nullable(from_inner), TypeShape::Nullable(to_inner)) => {
                let inner_expr = self.convert(direction, from_inner, to_inner, "present");
                let target_type = self.format_shape(target_alias, to);

                format!("({value} is {{ }} present ? ({target_type})({inner_expr}) : null)")
            }
            (TypeShape::Nullable(from_inner), to_shape) => {
                let inner_expr = self.convert(direction, from_inner, to_shape, "present");

                format!(
                    "({value} is {{ }} present ? {inner_expr} : throw new {MIGRATION_EXCEPTION}(\"missing required value\"))"
                )
            }
            (from_shape, TypeShape::Nullable(to_inner)) => {
                let inner_expr = self.convert(direction, from_shape, to_inner, value);
                let target_type = self.format_shape(target_alias, to);

                format!("(({target_type})({inner_expr}))")
            }
            (from_shape, to_shape) => {
                let ((Direction::Up, _, Some(newer)) | (Direction::Down, Some(newer), _)) = (
                    direction,
                    from_shape.declared_name(),
                    to_shape.declared_name(),
                ) else {
                    unreachable!("a convertible declared type converts to a declared type");
                };
                let method = Self::to_method_name(direction, newer);

                format!("{method}({value})")
            }
        }
    }

    fn convert_number(from: NumberKind, to: NumberKind, value: &str) -> String {
        let from_ty = from.to_cs_type();
        let to_ty = to.to_cs_type();

        if from_ty == to_ty {
            return value.to_owned();
        }

        match NumericConversion::classify(from, to) {
            Some(NumericConversion::Identity) => value.to_owned(),
            Some(NumericConversion::Widen) => format!("({to_ty})({value})"),
            Some(NumericConversion::CheckedNarrow) => {
                let (min_expr, max_expr) = Self::narrow_range_check(from, to, value);

                format!(
                    "(({min_expr} || {max_expr}) ? throw new {MIGRATION_EXCEPTION}(\"numeric value out of range\") : ({to_ty})({value}))"
                )
            }
            None => unreachable!("only convertible numeric kinds reach codegen"),
        }
    }

    fn narrow_range_check(from: NumberKind, to: NumberKind, value: &str) -> (String, String) {
        let is_from_unsigned = matches!(
            from,
            NumberKind::U8
                | NumberKind::U16
                | NumberKind::U32
                | NumberKind::U64
                | NumberKind::Fixed32
                | NumberKind::Fixed64
        );
        let is_to_unsigned = matches!(
            to,
            NumberKind::U8
                | NumberKind::U16
                | NumberKind::U32
                | NumberKind::U64
                | NumberKind::Fixed32
                | NumberKind::Fixed64
        );
        let to_ty = to.to_cs_type();

        match (is_from_unsigned, is_to_unsigned) {
            (true, true) => {
                // Both unsigned: lower bound is always 0, compare upper bound in ulong.
                let max = format!("(ulong){to_ty}.MaxValue");

                ("false".to_owned(), format!("(ulong)({value}) > {max}"))
            }
            (false, true) => {
                // Signed to unsigned: negative fails; upper bound compared in ulong after non-negative check.
                let max = format!("(ulong){to_ty}.MaxValue");

                (
                    format!("(long)({value}) < 0L"),
                    format!("(ulong)({value}) > {max}"),
                )
            }
            (true, false) => {
                // Unsigned to signed: lower bound always >= 0, compare upper bound in ulong.
                let max = format!("(ulong){to_ty}.MaxValue");

                ("false".to_owned(), format!("(ulong)({value}) > {max}"))
            }
            (false, false) => {
                // Both signed: compare in long.
                let min = format!("(long){to_ty}.MinValue");
                let max = format!("(long){to_ty}.MaxValue");

                (
                    format!("(long)({value}) < {min}"),
                    format!("(long)({value}) > {max}"),
                )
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

    #[must_use]
    pub fn format_constructor_args(
        &self,
        direction: Direction,
        from_owner: &str,
        from: &[&Field],
        (to_path, hook_path, to_owner, to): (&str, &str, &str, &[&Field]),
        source_var: &str,
    ) -> Vec<String> {
        let alignment = TypeMigration::pair_fields(direction, from, to);
        let rules = self.migration.rules().find_rule_set(direction);
        let mut args = Vec::new();

        for (from_field, to_field) in &alignment.pairs {
            let param = to_field.to_parameter_name();
            let field_path = format!("{to_path}.{}", to_field.name);
            let expr = if rules.is_field_manual(&field_path) {
                let hook = Self::to_field_method_name(direction, hook_path, &to_field.name);

                format!("{hook}({source_var})")
            } else {
                self.convert_field(direction, from_owner, from_field, to_field, source_var)
            };

            args.push(format!("{param}: {expr}"));
        }

        for field in &alignment.target_only {
            let field_path = format!("{to_path}.{}", field.name);
            let param = field.to_parameter_name();

            if rules.is_field_manual(&field_path) {
                let hook = Self::to_field_method_name(direction, hook_path, &field.name);

                args.push(format!("{param}: {hook}({source_var})"));
            } else if let Some(fill) = rules.find_fill(&field_path) {
                let expr = self.generate_fill(direction, from_owner, fill, field, from, source_var);

                args.push(format!("{param}: {expr}"));
            }
        }

        let _ = to_owner;

        args
    }

    /// The first argument of each struct calls the migration method and binds the result to a variable for its other
    /// arguments.
    #[must_use]
    pub fn format_manual_struct_args(
        direction: Direction,
        hook_path: &str,
        manual_structs: &[ManualStruct<'_>],
        source_var: &str,
    ) -> Vec<String> {
        manual_structs
            .iter()
            .flat_map(|manual_struct| {
                let owner = manual_struct.declaration.name.to_pascal_name();
                let hook = Self::to_field_method_name(direction, hook_path, &manual_struct.field.name);
                let variable = Self::to_variable_name(manual_struct.field, "Fields");

                manual_struct
                    .properties
                    .iter()
                    .enumerate()
                    .map(move |(index, property)| {
                        let value = if index == 0 {
                            let message = format!("`{hook}` returned null").to_string_literal();

                            format!(
                                "({hook}({source_var}) is {{ }} {variable} ? {variable} : throw new {MIGRATION_EXCEPTION}({message}))"
                            )
                        } else {
                            variable.clone()
                        };

                        format!(
                            "{}: {value}.{}",
                            property.to_parameter_name(),
                            property.to_property_name(&owner)
                        )
                    })
            })
            .collect()
    }

    fn to_variable_name(field: &Field, suffix: &str) -> String {
        format!("{}{suffix}", Name::from_snake(&field.name).to_camel())
    }

    #[must_use]
    pub fn format_default_args(
        &self,
        direction: Direction,
        from: &[&Field],
        (to_path, to): (&str, &[&Field]),
    ) -> Vec<String> {
        let rules = self.migration.rules().find_rule_set(direction);
        let target = self.migration.resolve_target(direction);
        let target_alias = self.resolve_target_alias(direction);

        TypeMigration::pair_fields(direction, from, to)
            .target_only
            .iter()
            .filter(|field| {
                let path = format!("{to_path}.{}", field.name);

                !rules.is_field_manual(&path) && rules.find_fill(&path).is_none()
            })
            .map(|field| {
                let value = target.resolve_default(field).map_or_else(
                    || "default".to_owned(),
                    |default| {
                        let shape = target.resolve_shape(field.ty.non_null());

                        self.format_value(target_alias, &default, &shape)
                    },
                );

                format!("{}: {value}", field.to_parameter_name())
            })
            .collect()
    }

    pub(crate) fn convert_field(
        &self,
        direction: Direction,
        from_owner: &str,
        from: &Field,
        to: &Field,
        source_var: &str,
    ) -> String {
        let (source_schema, target_schema) = (
            self.migration.resolve_source(direction),
            self.migration.resolve_target(direction),
        );
        let target_alias = self.resolve_target_alias(direction);
        let access = format!("{source_var}.{}", from.to_property_name(from_owner));
        let from_inner = source_schema.resolve_shape(from.ty.non_null());
        let to_inner = target_schema.resolve_shape(to.ty.non_null());
        let from_presence = PresenceKind::of(from);
        let to_presence = PresenceKind::of(to);
        let needs = Self::needs_conversion(&from_inner, &to_inner);
        let to_inner_type = self.format_shape(target_alias, &to_inner);
        let to_nullable_type = format!("{to_inner_type}?");
        let to_opt_nullable_type = format!("{OPTIONAL_TYPE}<{to_nullable_type}>");

        // Pattern variables are scoped to the constructor call, so their names must be unique per target field.
        let variable = Self::to_variable_name(to, "Item");
        let convert_nullable = |expr: &str| {
            if needs {
                let inner = self.convert(direction, &from_inner, &to_inner, &variable);

                format!("({expr} is {{ }} {variable} ? ({to_nullable_type})({inner}) : null)")
            } else {
                expr.to_owned()
            }
        };

        match PresenceConversion::classify(from_presence, to_presence) {
            PresenceConversion::Same => match from_presence {
                PresenceKind::Required => self.convert(direction, &from_inner, &to_inner, &access),
                PresenceKind::Optional | PresenceKind::Nullable => convert_nullable(&access),
                PresenceKind::OptionalNullable => {
                    if needs {
                        let inner = self.convert(direction, &from_inner, &to_inner, &variable);

                        format!(
                            "({access}.HasValue ? new {to_opt_nullable_type}({access}.Value is {{ }} {variable} ? ({to_nullable_type})({inner}) : null) : default)"
                        )
                    } else {
                        access
                    }
                }
            },
            PresenceConversion::SwapOptionalNullable => convert_nullable(&access),
            PresenceConversion::Widen => match (from_presence, to_presence) {
                (PresenceKind::Required, PresenceKind::Optional | PresenceKind::Nullable) => {
                    let inner = self.convert(direction, &from_inner, &to_inner, &access);

                    format!("({to_nullable_type})({inner})")
                }
                (PresenceKind::Required, PresenceKind::OptionalNullable) => {
                    let inner = self.convert(direction, &from_inner, &to_inner, &access);

                    format!("new {to_opt_nullable_type}(({to_nullable_type})({inner}))")
                }
                (PresenceKind::Optional, PresenceKind::OptionalNullable) => {
                    let inner = self.convert(direction, &from_inner, &to_inner, &variable);

                    format!(
                        "({access} is {{ }} {variable} ? new {to_opt_nullable_type}(({to_nullable_type})({inner})) : default)"
                    )
                }
                (PresenceKind::Nullable, PresenceKind::OptionalNullable) => {
                    let inner = convert_nullable(&access);

                    format!("new {to_opt_nullable_type}({inner})")
                }
                _ => unreachable!("widen only covers these presence transitions"),
            },
            PresenceConversion::FlattenOptionalNullable => {
                let inner = self.convert(direction, &from_inner, &to_inner, &variable);

                format!(
                    "({access}.HasValue && {access}.Value is {{ }} {variable} ? ({to_nullable_type})({inner}) : null)"
                )
            }
            PresenceConversion::NarrowToRequired => {
                let inner = self.convert(direction, &from_inner, &to_inner, &variable);
                let fallback = match target_schema.resolve_default(to) {
                    Some(default) => self.format_value(target_alias, &default, &to_inner),
                    None => format!(
                        "throw new {MIGRATION_EXCEPTION}({})",
                        format!("missing required field `{}`", to.name).to_string_literal()
                    ),
                };

                if from_presence == PresenceKind::OptionalNullable {
                    format!(
                        "({access}.HasValue && {access}.Value is {{ }} {variable} ? {inner} : {fallback})"
                    )
                } else {
                    format!("({access} is {{ }} {variable} ? {inner} : {fallback})")
                }
            }
        }
    }

    pub(crate) fn format_value(&self, alias: &str, value: &Value, shape: &TypeShape<'_>) -> String {
        match (value, shape.non_null()) {
            (Value::Null, _) => "null".to_owned(),
            (Value::Bool(v), _) => v.to_string(),
            (Value::Char(v), _) => u32::from(*v).to_string(),
            (Value::Text(text), _) => text.to_string_literal(),
            (Value::Member { name: member, .. }, TypeShape::Enumeration(name)) => {
                format!(
                    "{}.{}",
                    self.qualify_type(alias, name),
                    member.to_pascal_name()
                )
            }
            (Value::Member { value, .. }, _) => value.to_string(),
            (Value::Integer(v), TypeShape::Number(kind, _)) => kind.format_integer(*v),
            (Value::Integer(v), _) => v.to_string(),
            (Value::Float(v), TypeShape::Number(NumberKind::F32, _)) => {
                format!("{}f", v.to_cs_literal())
            }
            (Value::Float(v), _) => v.to_cs_literal(),
            (Value::List(items), TypeShape::List(item, _)) if items.is_empty() => {
                format!(
                    "global::System.Array.Empty<{}>()",
                    self.format_shape(alias, item)
                )
            }
            (Value::List(items), TypeShape::List(item, _)) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|v| self.format_value(alias, v, item))
                    .collect();

                format!(
                    "new {}[] {{ {} }}",
                    self.format_shape(alias, item),
                    items.join(", ")
                )
            }
            (Value::Record(entries), TypeShape::Record { key, value, .. }) => {
                let entries: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| {
                        format!(
                            "[{}] = {}",
                            self.format_value(alias, k, key),
                            self.format_value(alias, v, value)
                        )
                    })
                    .collect();
                let dict = format!(
                    "new global::System.Collections.Generic.Dictionary<{}, {}>",
                    self.format_shape(alias, key),
                    self.format_shape(alias, value)
                );

                if entries.is_empty() {
                    format!("{dict}()")
                } else {
                    format!("{dict} {{ {} }}", entries.join(", "))
                }
            }
            (Value::StructDefaults, TypeShape::Struct(name)) => {
                format!("new {}()", self.qualify_type(alias, name))
            }
            _ => unreachable!("SchemaCheck verifies values match their types"),
        }
    }

    fn generate_fill(
        &self,
        direction: Direction,
        from_owner: &str,
        fill: &FillSource,
        field: &Field,
        from: &[&Field],
        source_var: &str,
    ) -> String {
        let (source_schema, target_schema): (&Schema, &Schema) = (
            self.migration.resolve_source(direction),
            self.migration.resolve_target(direction),
        );
        let source_alias = self.resolve_source_alias(direction);
        let target_alias = self.resolve_target_alias(direction);
        let target_shape = target_schema.resolve_shape(&field.ty);

        let map_literal = |literal: &Literal| {
            let value = target_schema
                .resolve_value(literal, &field.ty)
                .expect("a fill literal is a value of the field's type");

            self.format_value(target_alias, &value, &target_shape)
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
                self.convert_field(direction, from_owner, find_source(name), field, source_var)
            }
            FillSource::Map {
                field: name,
                values,
            } => {
                let source_field = find_source(name);
                let access = format!("{source_var}.{}", source_field.to_property_name(from_owner));
                let source_shape = source_schema.resolve_shape(&source_field.ty);
                let mut branches: Vec<String> = values
                    .iter()
                    .map(|(from_literal, to_literal)| {
                        let pattern = source_schema
                            .resolve_value(from_literal, &source_field.ty)
                            .expect("a mapped value is a value of the source field's type");

                        format!(
                            "{} => {}",
                            self.format_value(source_alias, &pattern, &source_shape),
                            map_literal(to_literal)
                        )
                    })
                    .collect();

                // C# reports a default branch as unreachable (CS8510) if both `bool` values have a branch.
                if source_shape != TypeShape::Bool || values.len() != 2 {
                    let err_msg = format!("`{name}` has a value that maps to no `{}`", field.name)
                        .to_string_literal();

                    branches.push(format!("_ => throw new {MIGRATION_EXCEPTION}({err_msg})"));
                }

                format!("({access} switch {{ {} }})", branches.join(", "))
            }
        }
    }

    pub(crate) fn needs_conversion(from: &TypeShape<'_>, to: &TypeShape<'_>) -> bool {
        match (from, to) {
            (TypeShape::Number(a, _), TypeShape::Number(b, _)) => a.to_cs_type() != b.to_cs_type(),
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
