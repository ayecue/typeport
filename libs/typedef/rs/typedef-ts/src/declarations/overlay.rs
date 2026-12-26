use oxc_ast::ast::{BinaryOperator, ClassElement, Expression};
use oxc_span::SPAN;
use typedef_schema::{Field, OverlayChange, TypeDeclaration, TypeShape};

use super::TsDeclarationBuilder;
use crate::ast::{ClassMemberModifiers, Parameter};
use crate::type_mapper::names::TsName;

const APPLY: &str = "apply";
const ORIGINAL: &str = "original";
const MAP: &str = "Map";

impl<'t, 'a> TsDeclarationBuilder<'_, 't, 'a> {
    pub(super) fn generate_overlay_apply(&self, original: &'t TypeDeclaration) -> ClassElement<'a> {
        let ts = self.types.ts();
        let class_name = self.types.map_declared_name(&original.name);
        let fields = self.schema.resolve_struct_properties(original);
        let properties: Vec<String> = fields
            .iter()
            .map(|field| field.name.to_property_name())
            .collect();
        let values = fields
            .iter()
            .zip(&properties)
            .map(|(field, property)| {
                (
                    property.as_str(),
                    self.generate_overlay_value(field, property),
                )
            })
            .collect();

        ts.create_method(
            SPAN,
            APPLY,
            vec![Parameter::new(
                ORIGINAL,
                ts.create_type(&class_name, Vec::new()),
            )],
            ts.create_type(&class_name, Vec::new()),
            vec![ts.create_return(Some(
                ts.create_new(ts.create_id(&class_name), vec![ts.create_object(values)]),
            ))],
            ClassMemberModifiers::NONE,
        )
    }

    fn generate_overlay_value(&self, field: &Field, property: &str) -> Expression<'a> {
        let ts = self.types.ts();
        let overlay = || ts.create_member(ts.create_this(), property);
        let original = || ts.create_member(ts.create_id(ORIGINAL), property);
        let value = match self.schema.resolve_overlay_change(field) {
            OverlayChange::Replace => overlay(),
            OverlayChange::MergeEntries => match self.schema.resolve_shape(&field.ty) {
                TypeShape::Record { key, .. } if !matches!(*key, TypeShape::String(..)) => ts
                    .create_new(
                        ts.create_global(MAP),
                        vec![ts.create_array_spread(vec![original(), overlay()])],
                    ),
                _ => ts.create_object_spread(vec![original(), overlay()]),
            },
            OverlayChange::Apply(structure) => {
                let base = if field.ty.is_nullable() || field.optional {
                    let defaults = if self.schema.resolve_struct_properties(structure).is_empty() {
                        Vec::new()
                    } else {
                        vec![ts.create_object(Vec::new())]
                    };
                    let class_name = self.types.map_declared_name(&structure.name);

                    ts.create_coalesce(
                        original(),
                        ts.create_new(ts.create_id(&class_name), defaults),
                    )
                } else {
                    original()
                };
                let application = ts.create_method_call(overlay(), APPLY, vec![base]);

                if field.ty.is_nullable() {
                    ts.create_conditional(
                        ts.create_binary(
                            overlay(),
                            BinaryOperator::StrictEquality,
                            ts.create_null_literal(),
                        ),
                        ts.create_null_literal(),
                        application,
                    )
                } else {
                    application
                }
            }
        };

        ts.create_conditional(
            ts.create_binary(
                overlay(),
                BinaryOperator::StrictEquality,
                ts.create_undefined_literal(),
            ),
            original(),
            value,
        )
    }
}
