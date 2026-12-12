use oxc_ast::ast::Statement;
use oxc_span::{SPAN, Span};
use typedef_schema::{Payload, TypeDeclaration, TypeShape, Variant};

use super::{
    BODY_PARAMETER, FIELDS_INTERFACE, TsDeclarationBuilder, TsFieldMemberBuilder, VALUE_PROPERTY,
};
use crate::ast::{ClassMemberModifiers, InterfaceProperty, Parameter};
use crate::declarations::metadata::{DOCS, TAGS};
use crate::runtime::{BODY_SYMBOL, TAG_SYMBOL};

impl<'t, 'a> TsDeclarationBuilder<'_, 't, 'a> {
    pub(super) fn generate_union(
        &self,
        declaration: &'t TypeDeclaration,
        variants: &'t [Variant],
    ) -> Vec<Statement<'a>> {
        let ts = self.types.ts();
        let name = &declaration.name;
        let mut elements: Vec<_> = self
            .metadata
            .generate_docs(&declaration.docs)
            .map(|docs| {
                ts.create_property(
                    SPAN,
                    DOCS,
                    Some(ts.create_string_type()),
                    Some(docs),
                    ClassMemberModifiers::STATIC_READONLY,
                )
            })
            .into_iter()
            .collect();

        elements.push(ts.create_property(
            SPAN,
            TAGS,
            Some(self.metadata.generate_list_type(TAG_SYMBOL)),
            Some(self.metadata.generate_tags(&declaration.tags)),
            ClassMemberModifiers::STATIC_READONLY,
        ));

        for codec in &self.codecs {
            elements.extend(codec.generate_union_members(declaration));
        }

        let namespace = variants
            .iter()
            .flat_map(|variant| self.generate_variant(declaration, variant))
            .collect();

        vec![
            ts.create_class(
                ts.attach_docs(&declaration.docs),
                name,
                true,
                None,
                elements,
            ),
            ts.create_namespace(name, namespace),
        ]
    }

    fn generate_variant(
        &self,
        union: &'t TypeDeclaration,
        variant: &'t Variant,
    ) -> Vec<Statement<'a>> {
        let ts = self.types.ts();
        let name = &variant.name;
        let class_name = format!("{}.{name}", union.name);
        let span = ts.attach_docs(&variant.docs);
        let fields = match &variant.payload {
            Payload::Value(ty) => {
                return self.generate_value_variant(
                    span,
                    union,
                    variant,
                    &class_name,
                    &self.schema.resolve_shape(ty),
                );
            }
            Payload::Unit => &[][..],
            Payload::Fields(fields) => fields,
        };
        let members = TsFieldMemberBuilder::new(self.types, self.schema, fields, class_name);
        let mut elements = self.metadata.generate_static_members(
            &variant.docs,
            &variant.tags,
            self.metadata.generate_field_metadata(members.properties()),
            false,
        );

        elements.extend(members.generate_body_members(true));
        elements.extend(members.generate_getters());

        for codec in &self.codecs {
            elements.extend(codec.generate_variant_members(union, variant));
        }

        let mut statements = vec![ts.create_class(
            span,
            name,
            false,
            Some((ts.create_id(&union.name), Vec::new())),
            elements,
        )];
        let interfaces = members.generate_interfaces();

        if !interfaces.is_empty() {
            statements.push(ts.create_namespace(name, interfaces));
        }

        statements
    }

    fn generate_value_variant(
        &self,
        span: Span,
        union: &'t TypeDeclaration,
        variant: &'t Variant,
        class_name: &str,
        shape: &TypeShape<'_>,
    ) -> Vec<Statement<'a>> {
        let ts = self.types.ts();
        let name = &variant.name;
        let fields_type = format!("{class_name}.{FIELDS_INTERFACE}");
        let mut elements = self.metadata.generate_static_members(
            &variant.docs,
            &variant.tags,
            self.metadata.generate_value_field_metadata(shape),
            false,
        );

        elements.extend([
            ts.create_computed_property(
                ts.create_id(ts.import_runtime(BODY_SYMBOL)),
                ts.create_type(&fields_type, Vec::new()),
                ClassMemberModifiers::PROTECTED_READONLY,
            ),
            ts.create_constructor(
                vec![Parameter::new(
                    BODY_PARAMETER,
                    ts.create_type(&fields_type, Vec::new()),
                )],
                vec![
                    ts.create_expression_statement(ts.create_call(ts.create_super(), Vec::new())),
                    ts.create_expression_statement(ts.create_assignment(
                        ts.create_index(
                            ts.create_this(),
                            ts.create_id(ts.import_runtime(BODY_SYMBOL)),
                        ),
                        ts.create_id(BODY_PARAMETER),
                    )),
                ],
            ),
            ts.create_getter(
                SPAN,
                VALUE_PROPERTY,
                self.types.map_type(shape),
                vec![ts.create_return(Some(ts.create_member(
                    ts.create_index(
                        ts.create_this(),
                        ts.create_id(ts.import_runtime(BODY_SYMBOL)),
                    ),
                    VALUE_PROPERTY,
                )))],
            ),
        ]);

        for codec in &self.codecs {
            elements.extend(codec.generate_variant_members(union, variant));
        }

        let fields = ts.create_interface(
            FIELDS_INTERFACE,
            vec![InterfaceProperty {
                name: VALUE_PROPERTY.to_owned(),
                optional: false,
                ty: self.types.map_type(shape),
            }],
        );

        vec![
            ts.create_class(
                span,
                name,
                false,
                Some((ts.create_id(&union.name), Vec::new())),
                elements,
            ),
            ts.create_namespace(name, vec![fields]),
        ]
    }
}
