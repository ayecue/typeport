use typedef_schema::{
    ConversionKind, Field, FillSource, Member, Payload, PayloadConversion, PresenceKind,
    TypeConversion, TypeKind, Variant,
};

use super::{CsMigrationBuilder, MIGRATION_EXCEPTION, OPTIONAL_TYPE};
use crate::syntax::code::CsCode;
use crate::syntax::text::{CsFieldName, CsText};

impl CsMigrationBuilder<'_> {
    pub fn write_conversion_methods(&self, code: &mut CsCode, conversion: &TypeConversion<'_>) {
        self.write_method(code, conversion);

        if conversion.kind == ConversionKind::Automatic {
            self.write_field_hook_methods(code, conversion);
        }
    }

    fn write_field_hook_methods(&self, code: &mut CsCode, conversion: &TypeConversion<'_>) {
        let direction = conversion.direction;
        let target = self.migration.resolve_target(direction);
        let source_alias = self.resolve_source_alias(direction);
        let target_alias = self.resolve_target_alias(direction);
        let from_type = self.qualify_type(source_alias, &conversion.from.name);

        match (&conversion.from.kind, &conversion.to.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => {
                let target_fields = target.resolve_struct_fields(conversion.to);

                for field in
                    self.collect_manual_fields(direction, &conversion.to.name, &target_fields)
                {
                    let hook = Self::to_field_method_name(
                        direction,
                        &conversion.newer().name,
                        &field.name,
                    );
                    let ret = self.format_field_type(target_alias, target, field);

                    code.write_line("");
                    code.write_line(format!("public abstract {ret} {hook}({from_type} value);"));
                }
            }
            (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                for variant in from_variants {
                    let pair = self
                        .migration
                        .find_item_pair(direction, &conversion.from.name, variant, to_variants)
                        .expect("an automatic conversion pairs every variant");
                    let Payload::Fields(to_fields) = &pair.payload else {
                        continue;
                    };
                    let target_fields: Vec<&Field> = to_fields.iter().collect();
                    let to_path = format!("{}.{}", conversion.to.name, pair.name);
                    let hook_path = format!("{}.{}", conversion.newer().name, pair.name);
                    let from_variant_type =
                        format!("{from_type}.{}", variant.name.to_pascal_name());

                    for field in self.collect_manual_fields(direction, &to_path, &target_fields) {
                        let hook = Self::to_field_method_name(direction, &hook_path, &field.name);
                        let ret = self.format_field_type(target_alias, target, field);

                        code.write_line("");
                        code.write_line(format!(
                            "public abstract {ret} {hook}({from_variant_type} value);"
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    fn write_method(&self, code: &mut CsCode, conversion: &TypeConversion<'_>) {
        let direction = conversion.direction;
        let name = Self::to_method_name(direction, &conversion.newer().name);
        let source_alias = self.resolve_source_alias(direction);
        let target_alias = self.resolve_target_alias(direction);
        let from_type = self.qualify_type(source_alias, &conversion.from.name);
        let to_type = self.qualify_type(target_alias, &conversion.to.name);

        match conversion.kind {
            ConversionKind::Manual => {
                code.write_line(format!(
                    "public abstract {to_type} {name}({from_type} value);"
                ));

                return;
            }
            ConversionKind::Unavailable => {
                let description = format!(
                    "`{}` doesn't convert {}",
                    conversion.from.name,
                    direction.prefix()
                )
                .to_string_literal();

                code.write_block(
                    format!("public virtual {to_type} {name}({from_type} value)"),
                    |code| {
                        code.write_line(format!("throw new {MIGRATION_EXCEPTION}({description});"));
                    },
                );

                return;
            }
            ConversionKind::Automatic => {}
        }

        let (source, target) = (
            self.migration.resolve_source(direction),
            self.migration.resolve_target(direction),
        );

        code.write_block(
            format!("public virtual {to_type} {name}({from_type} value)"),
            |code| match (&conversion.from.kind, &conversion.to.kind) {
                (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => {
                    let from_owner = conversion.from.name.to_pascal_name();
                    let to_owner = conversion.to.name.to_pascal_name();
                    let from_fields = source.resolve_struct_properties(conversion.from);
                    let hook_path = &conversion.newer().name;
                    let target_partition = self.migration.partition_target_fields(
                        direction,
                        &conversion.to.name,
                        &target.resolve_struct_fields(conversion.to),
                    );
                    let mut args = Self::format_manual_struct_args(
                        direction,
                        hook_path,
                        &target_partition.manual_structs,
                        "value",
                    );

                    args.extend(self.format_constructor_args(
                        direction,
                        &from_owner,
                        &from_fields,
                        (
                            &conversion.to.name,
                            hook_path,
                            &to_owner,
                            &target_partition.fields,
                        ),
                        "value",
                    ));

                    code.write_line(format!("return new {to_type}({});", args.join(", ")));
                }
                (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                    code.write_block_with_suffix("return value switch", ";", |code| {
                        for variant in from_variants {
                            let pair = self
                                .migration
                                .find_item_pair(
                                    direction,
                                    &conversion.from.name,
                                    variant,
                                    to_variants,
                                )
                                .expect("an automatic conversion pairs every variant");
                            let branch = self.format_variant_branch(
                                conversion, variant, pair, &from_type, &to_type,
                            );

                            code.write_line(format!("{branch},"));
                        }

                        let msg =
                            format!("no variant of `{}`", conversion.from.name).to_string_literal();

                        code.write_line(format!("_ => throw new {MIGRATION_EXCEPTION}({msg}),"));
                    });
                }
                (TypeKind::Enumeration(from_members), TypeKind::Enumeration(to_members)) => {
                    self.write_enumeration_body(
                        code,
                        conversion,
                        from_members,
                        to_members,
                        &from_type,
                        &to_type,
                    );
                }
                _ => unreachable!("an automatic conversion converts a type to one of its kind"),
            },
        );
    }

    fn format_variant_branch<'v>(
        &self,
        conversion: &TypeConversion<'_>,
        from: &Variant,
        to: &'v Variant,
        from_type: &str,
        to_type: &str,
    ) -> String {
        let direction = conversion.direction;
        let (source, target) = (
            self.migration.resolve_source(direction),
            self.migration.resolve_target(direction),
        );
        let target_alias = self.resolve_target_alias(direction);
        let from_variant_name = from.name.to_pascal_name();
        let to_variant_name = to.name.to_pascal_name();
        let from_variant = format!("{from_type}.{from_variant_name}");
        let to_variant = format!("{to_type}.{to_variant_name}");
        let to_path = format!("{}.{}", conversion.to.name, to.name);
        let hook_path = format!("{}.{}", conversion.newer().name, to.name);
        let payload_conversion = self
            .migration
            .resolve_payload_conversion(
                direction,
                (&conversion.from.name, from),
                (&conversion.to.name, to),
            )
            .expect("an automatic union conversion has a valid payload conversion");

        let partition_target_fields = |to_fields: &'v [Field]| {
            self.migration.partition_target_fields(
                direction,
                &to_path,
                &to_fields.iter().collect::<Vec<_>>(),
            )
        };

        match payload_conversion {
            PayloadConversion::UnitToUnit | PayloadConversion::FieldsToUnit => {
                format!("{from_variant} => new {to_variant}()")
            }
            PayloadConversion::ValueToValue => {
                let (Payload::Value(from_value), Payload::Value(to_value)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let converted = self.convert(
                    direction,
                    &source.resolve_shape(from_value),
                    &target.resolve_shape(to_value),
                    "variant.Value",
                );

                format!("{from_variant} variant => new {to_variant}({converted})")
            }
            PayloadConversion::FieldsToFields => {
                let (Payload::Fields(from_fields), Payload::Fields(to_fields)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let target_partition = partition_target_fields(to_fields);
                let mut args = Self::format_manual_struct_args(
                    direction,
                    &hook_path,
                    &target_partition.manual_structs,
                    "variant",
                );

                args.extend(self.format_constructor_args(
                    direction,
                    &from_variant_name,
                    &source.flatten_fields(from_fields),
                    (
                        &to_path,
                        &hook_path,
                        &to_variant_name,
                        &target_partition.fields,
                    ),
                    "variant",
                ));

                format!(
                    "{from_variant} variant => new {to_variant}({})",
                    args.join(", ")
                )
            }
            PayloadConversion::UnitToFields => {
                let Payload::Fields(to_fields) = &to.payload else {
                    unreachable!();
                };
                let target_partition = partition_target_fields(to_fields);
                let mut args = Self::format_manual_struct_args(
                    direction,
                    &hook_path,
                    &target_partition.manual_structs,
                    "variant",
                );

                args.extend(self.format_constructor_args(
                    direction,
                    &from_variant_name,
                    &[],
                    (
                        &to_path,
                        &hook_path,
                        &to_variant_name,
                        &target_partition.fields,
                    ),
                    "variant",
                ));

                format!(
                    "{from_variant} variant => new {to_variant}({})",
                    args.join(", ")
                )
            }
            PayloadConversion::ValueToFields { field_name } => {
                let (Payload::Value(from_value), Payload::Fields(to_fields)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let target_partition = partition_target_fields(to_fields);
                let rules = self.migration.rules().find_rule_set(direction);
                let from_shape = source.resolve_shape(from_value);
                let mut args = Self::format_manual_struct_args(
                    direction,
                    &hook_path,
                    &target_partition.manual_structs,
                    "variant",
                );

                for field in target_partition.fields {
                    let param = field.to_parameter_name();

                    if field.name == field_name {
                        let to_inner = target.resolve_shape(field.ty.non_null());
                        let converted =
                            self.convert(direction, &from_shape, &to_inner, "variant.Value");
                        let wrapped = match PresenceKind::of(field) {
                            PresenceKind::Required => converted,
                            PresenceKind::Optional | PresenceKind::Nullable => {
                                let ty = self.format_shape(target_alias, &to_inner);

                                format!("({ty}?)({converted})")
                            }
                            PresenceKind::OptionalNullable => {
                                let ty = self.format_shape(target_alias, &to_inner);

                                format!("new {OPTIONAL_TYPE}<{ty}?>(({ty}?)({converted}))")
                            }
                        };

                        args.push(format!("{param}: {wrapped}"));
                        continue;
                    }

                    let field_path = format!("{to_path}.{}", field.name);

                    if rules.is_field_manual(&field_path) {
                        let hook = Self::to_field_method_name(direction, &hook_path, &field.name);

                        args.push(format!("{param}: {hook}(variant)"));
                    } else if let Some(FillSource::Constant(literal)) = rules.find_fill(&field_path)
                    {
                        let resolved = target
                            .resolve_value(literal, &field.ty)
                            .expect("fill literal is valid");
                        let shape = target.resolve_shape(&field.ty);

                        args.push(format!(
                            "{param}: {}",
                            self.format_value(target_alias, &resolved, &shape)
                        ));
                    }
                }

                format!(
                    "{from_variant} variant => new {to_variant}({})",
                    args.join(", ")
                )
            }
            PayloadConversion::FieldsToValue { field_name } => {
                let (Payload::Fields(from_fields), Payload::Value(to_value)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let chosen: &Field = from_fields
                    .iter()
                    .find(|f| f.name == field_name)
                    .expect("chosen field exists");
                let access = format!("variant.{}", chosen.to_property_name(&from_variant_name));
                let to_shape = target.resolve_shape(to_value);
                let converted = if chosen.optional {
                    let from_inner = source.resolve_shape(chosen.ty.non_null());
                    let inner = self.convert(direction, &from_inner, &to_shape, "item");
                    let msg =
                        format!("missing required field `{}`", chosen.name).to_string_literal();

                    format!(
                        "({access} is {{ }} item ? {inner} : throw new {MIGRATION_EXCEPTION}({msg}))"
                    )
                } else {
                    self.convert(
                        direction,
                        &source.resolve_shape(&chosen.ty),
                        &to_shape,
                        &access,
                    )
                };

                format!("{from_variant} variant => new {to_variant}({converted})")
            }
        }
    }

    fn write_enumeration_body(
        &self,
        code: &mut CsCode,
        conversion: &TypeConversion<'_>,
        from: &[Member],
        to: &[Member],
        from_type: &str,
        to_type: &str,
    ) {
        let direction = conversion.direction;
        let to_values: Vec<_> = Member::resolve_values(to).collect();
        let pairs: Vec<_> = Member::resolve_values(from)
            .map(|(value, member)| {
                let pair = self
                    .migration
                    .find_item_pair(direction, &conversion.from.name, member, to)
                    .expect("an automatic conversion pairs every member");
                let pair_value = to_values
                    .iter()
                    .find(|(_, candidate)| std::ptr::eq(*candidate, pair))
                    .map(|(value, _)| *value);

                (member, pair, pair_value == Some(value))
            })
            .collect();

        if pairs.iter().all(|(_, _, same)| *same) {
            code.write_line(format!("return ({to_type})value;"));

            return;
        }

        code.write_block_with_suffix("return value switch", ";", |code| {
            for (member, pair, _) in &pairs {
                code.write_line(format!(
                    "{from_type}.{} => {to_type}.{},",
                    member.name.to_pascal_name(),
                    pair.name.to_pascal_name()
                ));
            }

            let msg = format!("no member of `{}`", conversion.from.name).to_string_literal();

            code.write_line(format!("_ => throw new {MIGRATION_EXCEPTION}({msg}),"));
        });
    }
}
