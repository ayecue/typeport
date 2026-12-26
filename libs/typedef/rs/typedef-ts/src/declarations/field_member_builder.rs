use oxc_ast::ast::{BinaryOperator, ClassElement, Expression, Statement};
use typedef_schema::{Field, Schema, TypeDeclaration, TypeShape};

use super::{BODY_PARAMETER, FIELDS_INTERFACE, INIT_INTERFACE};
use crate::ast::{ClassMemberModifiers, InterfaceProperty, Parameter, Ts};
use crate::runtime::BODY_SYMBOL;
use crate::type_mapper::TsTypeMapper;
use crate::type_mapper::names::TsName;

pub struct TsFieldMemberBuilder<'r, 't, 'a> {
    ts: &'t Ts<'a>,
    types: &'r TsTypeMapper<'t, 'a>,
    schema: &'t Schema,
    properties: Vec<&'t Field>,
    flattened_fields: Vec<&'t Field>,
    own_property_start: usize,
    parent: Option<String>,
    class_name: String,
}

impl<'r, 't, 'a> TsFieldMemberBuilder<'r, 't, 'a> {
    #[must_use]
    pub fn new(
        types: &'r TsTypeMapper<'t, 'a>,
        schema: &'t Schema,
        fields: &'t [Field],
        class_name: String,
    ) -> Self {
        Self {
            ts: types.ts(),
            types,
            schema,
            properties: schema.flatten_fields(fields),
            flattened_fields: fields.iter().filter(|field| field.flatten).collect(),
            own_property_start: 0,
            parent: None,
            class_name,
        }
    }

    #[must_use]
    pub fn with_parent(mut self, parent: &'t TypeDeclaration) -> Self {
        let mut properties = self.schema.resolve_struct_properties(parent);

        self.own_property_start = properties.len();
        properties.append(&mut self.properties);
        self.properties = properties;
        self.parent = Some(self.types.map_declared_name(&parent.name));

        self
    }

    #[must_use]
    pub fn properties(&self) -> &[&'t Field] {
        &self.properties
    }

    fn own_properties(&self) -> &[&'t Field] {
        &self.properties[self.own_property_start..]
    }

    fn inherited_properties(&self) -> &[&'t Field] {
        &self.properties[..self.own_property_start]
    }

    #[must_use]
    pub fn has_properties(&self) -> bool {
        !self.properties.is_empty()
    }

    #[must_use]
    pub fn format_fields_type(&self) -> String {
        format!("{}.{FIELDS_INTERFACE}", self.class_name)
    }

    #[must_use]
    pub fn format_init_type(&self) -> String {
        let interface = if self.has_defaults() {
            INIT_INTERFACE
        } else {
            FIELDS_INTERFACE
        };

        format!("{}.{interface}", self.class_name)
    }

    fn has_defaults(&self) -> bool {
        self.has_defaults_in(&self.properties)
    }

    fn has_defaults_in(&self, properties: &[&Field]) -> bool {
        properties
            .iter()
            .any(|field| self.schema.resolve_default(field).is_some())
    }

    fn format_inherited_interface(&self, init: bool) -> Option<String> {
        let parent = self.parent.as_ref()?;
        let inherited_properties = self.inherited_properties();

        if inherited_properties.is_empty() {
            return None;
        }

        let interface = if init && self.has_defaults_in(inherited_properties) {
            INIT_INTERFACE
        } else {
            FIELDS_INTERFACE
        };

        Some(format!("{parent}.{interface}"))
    }

    /// Derived JavaScript constructors must call `super()` before accessing `this`.
    #[must_use]
    pub fn generate_body_members(&self, variant: bool) -> Vec<ClassElement<'a>> {
        let ts = self.ts;

        if !self.has_properties() {
            return Vec::new();
        }

        let body = || {
            ts.create_index(
                ts.create_this(),
                ts.create_id(ts.import_runtime(BODY_SYMBOL)),
            )
        };
        let inherits_body = !self.inherited_properties().is_empty();
        let mut statements = Vec::new();

        if inherits_body {
            statements.push(ts.create_expression_statement(
                ts.create_call(ts.create_super(), vec![ts.create_id(BODY_PARAMETER)]),
            ));
            if self.has_defaults_in(self.own_properties()) {
                statements.push(ts.create_expression_statement(ts.create_assignment(
                    body(),
                    self.generate_defaults(body(), self.own_properties()),
                )));
            }
        } else {
            if variant || self.parent.is_some() {
                statements.push(
                    ts.create_expression_statement(ts.create_call(ts.create_super(), Vec::new())),
                );
            }

            statements.push(ts.create_expression_statement(ts.create_assignment(
                body(),
                self.generate_defaults(ts.create_id(BODY_PARAMETER), &self.properties),
            )));
        }

        let modifiers = if inherits_body {
            ClassMemberModifiers::PROTECTED_DECLARED_READONLY
        } else {
            ClassMemberModifiers::PROTECTED_READONLY
        };

        vec![
            ts.create_computed_property(
                ts.create_id(ts.import_runtime(BODY_SYMBOL)),
                ts.create_type(&self.format_fields_type(), Vec::new()),
                modifiers,
            ),
            ts.create_constructor(
                vec![Parameter::new(
                    BODY_PARAMETER,
                    ts.create_type(&self.format_init_type(), Vec::new()),
                )],
                statements,
            ),
        ]
    }

    #[must_use]
    pub fn generate_getters(&self) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let flatten_getters = self.flattened_fields.iter().filter_map(|field| {
            let TypeShape::Struct(name) = self.schema.resolve_shape(&field.ty) else {
                return None;
            };
            let structure = self.schema.find_declaration(name)?;
            let properties: Vec<String> = self
                .schema
                .resolve_struct_properties(structure)
                .iter()
                .map(|property| property.name.to_property_name())
                .collect();
            let values = properties
                .iter()
                .map(|property| {
                    (
                        property.as_str(),
                        ts.create_member(
                            ts.create_index(
                                ts.create_this(),
                                ts.create_id(ts.import_runtime(BODY_SYMBOL)),
                            ),
                            property,
                        ),
                    )
                })
                .collect();
            let class_name = self.types.map_declared_name(name);

            Some(
                ts.create_getter(
                    ts.attach_docs(&field.docs),
                    &field.name.to_property_name(),
                    self.types
                        .map_field_type(field, &self.schema.resolve_shape(&field.ty)),
                    vec![ts.create_return(Some(
                        ts.create_new(ts.create_path(&class_name), vec![ts.create_object(values)]),
                    ))],
                ),
            )
        });

        self.own_properties()
            .iter()
            .map(|field| {
                let property = field.name.to_property_name();

                ts.create_getter(
                    ts.attach_docs(&field.docs),
                    &property,
                    self.types
                        .map_field_type(field, &self.schema.resolve_shape(&field.ty)),
                    vec![ts.create_return(Some(ts.create_member(
                        ts.create_index(
                            ts.create_this(),
                            ts.create_id(ts.import_runtime(BODY_SYMBOL)),
                        ),
                        &property,
                    )))],
                )
            })
            .chain(flatten_getters)
            .collect()
    }

    fn generate_defaults(&self, source: Expression<'a>, properties: &[&Field]) -> Expression<'a> {
        let ts = self.ts;
        let schema = self.schema;

        if !self.has_defaults_in(properties) {
            return source;
        }

        let defaults: Vec<_> = properties
            .iter()
            .filter_map(|field| {
                Some((
                    field.name.to_property_name(),
                    schema.resolve_shape(&field.ty),
                    schema.resolve_default(field)?,
                ))
            })
            .collect();
        let properties = defaults
            .iter()
            .map(|(property, shape, default)| {
                let body_access = || ts.create_member(ts.create_id(BODY_PARAMETER), property);
                let default = self.types.map_value(default, shape);
                let value = if matches!(shape, TypeShape::Nullable(_)) {
                    let absent = ts.create_binary(
                        body_access(),
                        BinaryOperator::StrictEquality,
                        ts.create_undefined_literal(),
                    );

                    ts.create_conditional(absent, default, body_access())
                } else {
                    ts.create_coalesce(body_access(), default)
                };

                (property.as_str(), value)
            })
            .collect();

        ts.create_object_with_spread(source, properties)
    }

    #[must_use]
    pub fn generate_interfaces(&self) -> Vec<Statement<'a>> {
        if !self.has_properties() {
            return Vec::new();
        }

        let mut interfaces = vec![self.generate_interface(FIELDS_INTERFACE, false)];

        if self.has_defaults() {
            interfaces.push(self.generate_interface(INIT_INTERFACE, true));
        }

        interfaces
    }

    fn generate_interface(&self, name: &str, defaults_optional: bool) -> Statement<'a> {
        let schema = self.schema;
        let base = self.format_inherited_interface(defaults_optional);
        let properties = if base.is_some() {
            self.own_properties()
        } else {
            &self.properties
        };
        let properties = properties
            .iter()
            .map(|field| InterfaceProperty {
                name: field.name.to_property_name(),
                optional: field.optional
                    || (defaults_optional && schema.resolve_default(field).is_some()),
                ty: self.types.map_type(&schema.resolve_shape(&field.ty)),
            })
            .collect();

        self.ts
            .create_interface_extension(name, base.as_deref(), properties)
    }
}
