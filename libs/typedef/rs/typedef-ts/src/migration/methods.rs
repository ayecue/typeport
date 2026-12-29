use oxc_ast::ast::{BinaryOperator, ClassElement, Statement};
use oxc_span::SPAN;
use typedef_schema::{
    ConversionKind, Field, FillSource, Member, Payload, PayloadConversion, TypeConversion,
    TypeKind, Variant,
};

use super::{
    BIGINT, DESCRIPTION, MAX, MIN, NARROW_BIGINT, NARROW_BIGINT_TO_NUMBER, NARROW_NUMBER,
    NARROW_NUMBER_TO_BIGINT, NEVER, NUMBER, RANGE_ERROR, REJECT_VALUE, STRING, TsMigrationBuilder,
    UNUSED_VALUE, VALUE,
};
use crate::ast::{ClassMemberModifiers, Parameter};
use crate::type_mapper::names::TsName;

impl<'a> TsMigrationBuilder<'_, 'a> {
    #[must_use]
    pub fn generate_methods(&self, conversions: &[TypeConversion<'_>]) -> Vec<ClassElement<'a>> {
        conversions
            .iter()
            .flat_map(|conversion| self.generate_methods_for_conversion(conversion))
            .collect()
    }

    fn generate_methods_for_conversion(
        &self,
        conversion: &TypeConversion<'_>,
    ) -> Vec<ClassElement<'a>> {
        let mut methods = vec![self.generate_method(conversion)];

        if conversion.kind == ConversionKind::Automatic {
            methods.extend(self.generate_field_hook_methods(conversion));
        }

        methods
    }

    fn generate_field_hook_methods(
        &self,
        conversion: &TypeConversion<'_>,
    ) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let direction = conversion.direction;
        let target = self.migration.resolve_target(direction);
        let source_types = self.resolve_source_types(direction);
        let target_types = self.resolve_target_types(direction);
        let from_class_name = source_types.map_declared_name(&conversion.from.name);
        let mut hooks = Vec::new();

        match (&conversion.from.kind, &conversion.to.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => {
                let target_properties = target.resolve_struct_properties(conversion.to);

                for field in
                    self.collect_manual_fields(direction, &conversion.to.name, &target_properties)
                {
                    let hook = Self::to_field_method_name(
                        direction,
                        &conversion.newer().name,
                        &field.name,
                    );
                    let shape = target.resolve_shape(&field.ty);
                    let return_type = target_types.map_field_type(field, &shape);

                    hooks.push(ts.create_abstract_method(
                        &hook,
                        vec![Parameter::new(
                            VALUE,
                            ts.create_type(&from_class_name, Vec::new()),
                        )],
                        return_type,
                    ));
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
                    let target_properties = target.flatten_fields(to_fields);
                    let to_path = format!("{}.{}", conversion.to.name, pair.name);
                    let hook_path = format!("{}.{}", conversion.newer().name, pair.name);
                    let from_variant_class = format!("{from_class_name}.{}", variant.name);

                    for field in self.collect_manual_fields(direction, &to_path, &target_properties)
                    {
                        let hook = Self::to_field_method_name(direction, &hook_path, &field.name);
                        let shape = target.resolve_shape(&field.ty);
                        let return_type = target_types.map_field_type(field, &shape);

                        hooks.push(ts.create_abstract_method(
                            &hook,
                            vec![Parameter::new(
                                VALUE,
                                ts.create_type(&from_variant_class, Vec::new()),
                            )],
                            return_type,
                        ));
                    }
                }
            }
            _ => {}
        }

        hooks
    }

    #[must_use]
    pub fn generate_helper_methods(&self) -> Vec<ClassElement<'a>> {
        let mut helpers = Vec::new();

        if self.is_reject_used.get() {
            helpers.push(self.generate_reject_method());
        }

        if self.is_narrow_number_used.get() {
            helpers.push(self.generate_narrow_number_method());
        }

        if self.is_narrow_number_to_bigint_used.get() {
            helpers.push(self.generate_narrow_number_to_bigint_method());
        }

        if self.is_narrow_bigint_used.get() {
            helpers.push(self.generate_narrow_bigint_method());
        }

        if self.is_narrow_bigint_to_number_used.get() {
            helpers.push(self.generate_narrow_bigint_to_number_method());
        }

        helpers
    }

    #[must_use]
    pub fn generate_class(&self, name: &str) -> Statement<'a> {
        let ts = self.ts;
        let mut members: Vec<ClassElement<'a>> = [
            typedef_schema::Direction::Up,
            typedef_schema::Direction::Down,
        ]
        .into_iter()
        .flat_map(|direction| {
            self.generate_methods(&self.migration.resolve_all_conversions(direction))
        })
        .collect();

        members.extend(self.generate_helper_methods());

        ts.create_class(SPAN, name, true, None, members)
    }

    fn generate_reject_method(&self) -> ClassElement<'a> {
        let ts = self.ts;

        ts.create_method(
            SPAN,
            REJECT_VALUE,
            vec![Parameter::new(
                DESCRIPTION,
                ts.create_type(STRING, Vec::new()),
            )],
            ts.create_type(NEVER, Vec::new()),
            vec![ts.create_throw(
                ts.create_new(ts.create_id(RANGE_ERROR), vec![ts.create_id(DESCRIPTION)]),
            )],
            ClassMemberModifiers::NONE,
        )
    }

    fn generate_narrow_number_method(&self) -> ClassElement<'a> {
        let ts = self.ts;
        let check = ts.create_or(
            ts.create_binary(
                ts.create_id(VALUE),
                BinaryOperator::LessThan,
                ts.create_id(MIN),
            ),
            ts.create_binary(
                ts.create_id(VALUE),
                BinaryOperator::GreaterThan,
                ts.create_id(MAX),
            ),
        );

        ts.create_method(
            SPAN,
            NARROW_NUMBER,
            vec![
                Parameter::new(VALUE, ts.create_number_type()),
                Parameter::new(MIN, ts.create_number_type()),
                Parameter::new(MAX, ts.create_number_type()),
            ],
            ts.create_number_type(),
            vec![
                ts.create_if(
                    check,
                    vec![ts.create_throw(ts.create_new(
                        ts.create_id(RANGE_ERROR),
                        vec![ts.create_string_literal("numeric value out of range")],
                    ))],
                    None,
                ),
                ts.create_return(Some(ts.create_id(VALUE))),
            ],
            ClassMemberModifiers::NONE,
        )
    }

    fn generate_narrow_number_to_bigint_method(&self) -> ClassElement<'a> {
        let ts = self.ts;

        ts.create_method(
            SPAN,
            NARROW_NUMBER_TO_BIGINT,
            vec![
                Parameter::new(VALUE, ts.create_number_type()),
                Parameter::new(MIN, ts.create_number_type()),
            ],
            ts.create_bigint_type(),
            vec![
                ts.create_if(
                    ts.create_binary(
                        ts.create_id(VALUE),
                        BinaryOperator::LessThan,
                        ts.create_id(MIN),
                    ),
                    vec![ts.create_throw(ts.create_new(
                        ts.create_id(RANGE_ERROR),
                        vec![ts.create_string_literal("numeric value out of range")],
                    ))],
                    None,
                ),
                ts.create_return(Some(
                    ts.create_call(ts.create_id(BIGINT), vec![ts.create_id(VALUE)]),
                )),
            ],
            ClassMemberModifiers::NONE,
        )
    }

    fn generate_narrow_bigint_method(&self) -> ClassElement<'a> {
        let ts = self.ts;
        let check = ts.create_or(
            ts.create_binary(
                ts.create_id(VALUE),
                BinaryOperator::LessThan,
                ts.create_id(MIN),
            ),
            ts.create_binary(
                ts.create_id(VALUE),
                BinaryOperator::GreaterThan,
                ts.create_id(MAX),
            ),
        );

        ts.create_method(
            SPAN,
            NARROW_BIGINT,
            vec![
                Parameter::new(VALUE, ts.create_bigint_type()),
                Parameter::new(MIN, ts.create_bigint_type()),
                Parameter::new(MAX, ts.create_bigint_type()),
            ],
            ts.create_bigint_type(),
            vec![
                ts.create_if(
                    check,
                    vec![ts.create_throw(ts.create_new(
                        ts.create_id(RANGE_ERROR),
                        vec![ts.create_string_literal("numeric value out of range")],
                    ))],
                    None,
                ),
                ts.create_return(Some(ts.create_id(VALUE))),
            ],
            ClassMemberModifiers::NONE,
        )
    }

    fn generate_narrow_bigint_to_number_method(&self) -> ClassElement<'a> {
        let ts = self.ts;
        let check = ts.create_or(
            ts.create_binary(
                ts.create_id(VALUE),
                BinaryOperator::LessThan,
                ts.create_id(MIN),
            ),
            ts.create_binary(
                ts.create_id(VALUE),
                BinaryOperator::GreaterThan,
                ts.create_id(MAX),
            ),
        );

        ts.create_method(
            SPAN,
            NARROW_BIGINT_TO_NUMBER,
            vec![
                Parameter::new(VALUE, ts.create_bigint_type()),
                Parameter::new(MIN, ts.create_bigint_type()),
                Parameter::new(MAX, ts.create_bigint_type()),
            ],
            ts.create_number_type(),
            vec![
                ts.create_if(
                    check,
                    vec![ts.create_throw(ts.create_new(
                        ts.create_id(RANGE_ERROR),
                        vec![ts.create_string_literal("numeric value out of range")],
                    ))],
                    None,
                ),
                ts.create_return(Some(
                    ts.create_call(ts.create_id(NUMBER), vec![ts.create_id(VALUE)]),
                )),
            ],
            ClassMemberModifiers::NONE,
        )
    }

    fn generate_method(&self, conversion: &TypeConversion<'_>) -> ClassElement<'a> {
        let ts = self.ts;
        let direction = conversion.direction;
        let name = Self::to_method_name(direction, &conversion.newer().name);
        let from_class_name = self
            .resolve_source_types(direction)
            .map_declared_name(&conversion.from.name);
        let to_class_name = self
            .resolve_target_types(direction)
            .map_declared_name(&conversion.to.name);
        let parameter = || Parameter::new(VALUE, ts.create_type(&from_class_name, Vec::new()));

        match conversion.kind {
            ConversionKind::Automatic => {}
            ConversionKind::Manual => {
                return ts.create_abstract_method(
                    &name,
                    vec![parameter()],
                    ts.create_type(&to_class_name, Vec::new()),
                );
            }
            ConversionKind::Unavailable => {
                return ts.create_method(
                    SPAN,
                    &name,
                    vec![Parameter::new(
                        UNUSED_VALUE,
                        ts.create_type(&from_class_name, Vec::new()),
                    )],
                    ts.create_type(&to_class_name, Vec::new()),
                    vec![ts.create_throw(ts.create_new(
                        ts.create_id(RANGE_ERROR),
                        vec![ts.create_string_literal(&format!(
                            "`{}` doesn't convert {}",
                            conversion.from.name,
                            direction.prefix()
                        ))],
                    ))],
                    ClassMemberModifiers::NONE,
                );
            }
        }

        let (source, target) = (
            self.migration.resolve_source(direction),
            self.migration.resolve_target(direction),
        );
        let body = match (&conversion.from.kind, &conversion.to.kind) {
            (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => {
                let target_properties = target.resolve_struct_properties(conversion.to);
                let properties = self.convert_properties_with_hook_path(
                    direction,
                    &source.resolve_struct_properties(conversion.from),
                    (
                        &conversion.to.name,
                        &conversion.newer().name,
                        &target_properties,
                    ),
                    VALUE,
                );

                vec![ts.create_return(Some(self.construct(
                    &to_class_name,
                    !target_properties.is_empty(),
                    properties,
                )))]
            }
            (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                let mut body: Vec<Statement<'a>> = from_variants
                    .iter()
                    .map(|variant| {
                        let pair = self
                            .migration
                            .find_item_pair(direction, &conversion.from.name, variant, to_variants)
                            .expect("an automatic conversion pairs every variant");

                        self.generate_variant_case(
                            conversion,
                            variant,
                            pair,
                            &from_class_name,
                            &to_class_name,
                        )
                    })
                    .collect();

                body.push(ts.create_throw(ts.create_new(
                    ts.create_id(RANGE_ERROR),
                    vec![ts.create_string_literal(&format!(
                        "no variant of `{}`",
                        conversion.from.name
                    ))],
                )));

                body
            }
            (TypeKind::Enumeration(from_members), TypeKind::Enumeration(to_members)) => self
                .generate_member_cases(
                    conversion,
                    from_members,
                    to_members,
                    &from_class_name,
                    &to_class_name,
                ),
            _ => unreachable!("an automatic conversion converts a type to one of its kind"),
        };

        ts.create_method(
            SPAN,
            &name,
            vec![parameter()],
            ts.create_type(&to_class_name, Vec::new()),
            body,
            ClassMemberModifiers::NONE,
        )
    }

    fn generate_variant_case(
        &self,
        conversion: &TypeConversion<'_>,
        from: &Variant,
        to: &Variant,
        from_class_name: &str,
        to_class_name: &str,
    ) -> Statement<'a> {
        let ts = self.ts;
        let direction = conversion.direction;
        let (source, target) = (
            self.migration.resolve_source(direction),
            self.migration.resolve_target(direction),
        );
        let from_variant = format!("{from_class_name}.{}", from.name);
        let to_variant = format!("{to_class_name}.{}", to.name);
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

        let value = match payload_conversion {
            PayloadConversion::UnitToUnit | PayloadConversion::FieldsToUnit => {
                self.construct(&to_variant, false, Vec::new())
            }
            PayloadConversion::ValueToValue => {
                let (Payload::Value(from_value), Payload::Value(to_value)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let path = format!("{VALUE}.{VALUE}");
                let value = self.convert(
                    direction,
                    &source.resolve_shape(from_value),
                    &target.resolve_shape(to_value),
                    &|| ts.create_path(&path),
                );

                self.construct(&to_variant, true, vec![(VALUE.to_owned(), value)])
            }
            PayloadConversion::FieldsToFields => {
                let (Payload::Fields(from_fields), Payload::Fields(to_fields)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let target_properties = target.flatten_fields(to_fields);
                let properties = self.convert_properties_with_hook_path(
                    direction,
                    &source.flatten_fields(from_fields),
                    (&to_path, &hook_path, &target_properties),
                    VALUE,
                );

                self.construct(&to_variant, !target_properties.is_empty(), properties)
            }
            PayloadConversion::UnitToFields => {
                let Payload::Fields(to_fields) = &to.payload else {
                    unreachable!();
                };
                let target_properties = target.flatten_fields(to_fields);
                let properties = self.convert_properties_with_hook_path(
                    direction,
                    &[],
                    (&to_path, &hook_path, &target_properties),
                    VALUE,
                );

                self.construct(&to_variant, !target_properties.is_empty(), properties)
            }
            PayloadConversion::ValueToFields { field_name } => {
                let (Payload::Value(from_value), Payload::Fields(to_fields)) =
                    (&from.payload, &to.payload)
                else {
                    unreachable!();
                };
                let target_properties = target.flatten_fields(to_fields);
                let rules = self.migration.rules().find_rule_set(direction);
                let from_shape = source.resolve_shape(from_value);
                let path = format!("{VALUE}.{VALUE}");
                let properties: Vec<(String, _)> = target_properties
                    .iter()
                    .filter_map(|field| {
                        let prop_name = field.name.to_property_name();

                        if field.name == field_name {
                            let to_inner = target.resolve_shape(field.ty.non_null());

                            return Some((
                                prop_name,
                                self.convert(direction, &from_shape, &to_inner, &|| {
                                    ts.create_path(&path)
                                }),
                            ));
                        }

                        let field_path = format!("{to_path}.{}", field.name);

                        if rules.is_field_manual(&field_path) {
                            let hook =
                                Self::to_field_method_name(direction, &hook_path, &field.name);

                            return Some((
                                prop_name,
                                ts.create_method_call(
                                    ts.create_this(),
                                    &hook,
                                    vec![ts.create_id(VALUE)],
                                ),
                            ));
                        }

                        if let Some(FillSource::Constant(literal)) = rules.find_fill(&field_path) {
                            let resolved = target
                                .resolve_value(literal, &field.ty)
                                .expect("fill literal is valid");
                            let shape = target.resolve_shape(&field.ty);

                            return Some((
                                prop_name,
                                self.resolve_target_types(direction)
                                    .map_value(&resolved, &shape),
                            ));
                        }

                        None
                    })
                    .collect();

                self.construct(&to_variant, !target_properties.is_empty(), properties)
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
                let path = format!("{VALUE}.{}", chosen.name.to_property_name());
                let access = || ts.create_path(&path);
                let to_shape = target.resolve_shape(to_value);
                let converted = if chosen.optional {
                    self.is_reject_used.set(true);

                    let from_inner = source.resolve_shape(chosen.ty.non_null());

                    ts.create_conditional(
                        ts.create_binary(
                            access(),
                            BinaryOperator::StrictEquality,
                            ts.create_undefined_literal(),
                        ),
                        ts.create_method_call(
                            ts.create_this(),
                            REJECT_VALUE,
                            vec![ts.create_string_literal(&format!(
                                "missing required field `{}`",
                                chosen.name
                            ))],
                        ),
                        self.convert(direction, &from_inner, &to_shape, &access),
                    )
                } else {
                    self.convert(
                        direction,
                        &source.resolve_shape(&chosen.ty),
                        &to_shape,
                        &access,
                    )
                };

                self.construct(&to_variant, true, vec![(VALUE.to_owned(), converted)])
            }
        };

        ts.create_if(
            ts.create_binary(
                ts.create_id(VALUE),
                BinaryOperator::Instanceof,
                ts.create_path(&from_variant),
            ),
            vec![ts.create_return(Some(value))],
            None,
        )
    }

    fn generate_member_cases(
        &self,
        conversion: &TypeConversion<'_>,
        from: &[Member],
        to: &[Member],
        from_class_name: &str,
        to_class_name: &str,
    ) -> Vec<Statement<'a>> {
        let ts = self.ts;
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

                (value, member, pair, pair_value == Some(value))
            })
            .collect();

        if pairs
            .iter()
            .all(|(_, _, _, has_same_value)| *has_same_value)
        {
            return vec![ts.create_return(Some(ts.create_as(
                ts.create_as(ts.create_id(VALUE), ts.create_unknown_type()),
                ts.create_type(to_class_name, Vec::new()),
            )))];
        }

        let mut body: Vec<Statement<'a>> = pairs
            .into_iter()
            .map(|(_, member, pair, _)| {
                ts.create_if(
                    ts.create_binary(
                        ts.create_id(VALUE),
                        BinaryOperator::StrictEquality,
                        ts.create_path(&format!("{from_class_name}.{}", member.name)),
                    ),
                    vec![ts.create_return(Some(
                        ts.create_path(&format!("{to_class_name}.{}", pair.name)),
                    ))],
                    None,
                )
            })
            .collect();

        body.push(ts.create_throw(ts.create_new(
            ts.create_id(RANGE_ERROR),
            vec![ts.create_string_literal(&format!("no member of `{}`", conversion.from.name))],
        )));

        body
    }
}
