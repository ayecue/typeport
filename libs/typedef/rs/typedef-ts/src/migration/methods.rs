use oxc_ast::ast::{BinaryOperator, ClassElement, Statement};
use oxc_span::SPAN;
use typedef_schema::{ConversionKind, Member, Payload, TypeConversion, TypeKind, Variant};

use super::{
    DESCRIPTION, NEVER, RANGE_ERROR, REJECT_VALUE, STRING, TsMigrationBuilder, UNUSED_VALUE, VALUE,
};
use crate::ast::{ClassMemberModifiers, Parameter};

impl<'a> TsMigrationBuilder<'_, 'a> {
    #[must_use]
    pub fn generate_methods(&self, conversions: &[TypeConversion<'_>]) -> Vec<ClassElement<'a>> {
        conversions
            .iter()
            .map(|conversion| self.generate_method(conversion))
            .collect()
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

        if self.is_reject_used.get() {
            members.push(self.generate_reject_method());
        }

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
                let properties = self.convert_properties(
                    direction,
                    &source.resolve_struct_properties(conversion.from),
                    (&conversion.to.name, &target_properties),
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
        let value = match (&from.payload, &to.payload) {
            (Payload::Value(from_value), Payload::Value(to_value)) => {
                let path = format!("{VALUE}.{VALUE}");
                let value = self.convert(
                    direction,
                    &source.resolve_shape(from_value),
                    &target.resolve_shape(to_value),
                    &|| ts.create_path(&path),
                );

                self.construct(&to_variant, true, vec![(VALUE.to_owned(), value)])
            }
            (Payload::Fields(from_fields), Payload::Fields(to_fields)) => {
                let target_properties = target.flatten_fields(to_fields);
                let properties = self.convert_properties(
                    direction,
                    &source.flatten_fields(from_fields),
                    (
                        &format!("{}.{}", conversion.to.name, to.name),
                        &target_properties,
                    ),
                    VALUE,
                );

                self.construct(&to_variant, !target_properties.is_empty(), properties)
            }
            _ => self.construct(&to_variant, false, Vec::new()),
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
