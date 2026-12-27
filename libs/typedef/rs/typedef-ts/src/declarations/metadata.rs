use oxc_ast::ast::{ClassElement, Expression, TSType};
use oxc_span::SPAN;
use typedef_schema::{
    DocumentationRef, Field, NumberKind, Schema, Tag, TagList, TypeRef, TypeShape, Value,
};

use crate::RuntimeSymbol;
use crate::ast::{ClassMemberModifiers, Ts};
use crate::declarations::VALUE_PROPERTY;
use crate::runtime::{FIELD_METADATA_SYMBOL, TAG_SYMBOL, VALUE_KIND_SYMBOL};
use crate::type_mapper::TsTypeMapper;
use crate::type_mapper::names::TsName;

pub const TAG_TYPE: &str = "Tag";
pub const FIELD_METADATA_TYPE: &str = "FieldMetadata";
pub const MEMBER_METADATA_TYPE: &str = "MemberMetadata";
pub(crate) const TAGS: &str = "tags";
pub(crate) const DOCS: &str = "docs";
const FIELDS: &str = "fields";
pub(crate) const MEMBERS: &str = "members";

pub struct TsMetadata<'r, 't, 'a> {
    ts: &'t Ts<'a>,
    types: &'r TsTypeMapper<'t, 'a>,
    schema: &'t Schema,
}

impl<'r, 't, 'a> TsMetadata<'r, 't, 'a> {
    #[must_use]
    pub fn new(types: &'r TsTypeMapper<'t, 'a>, schema: &'t Schema) -> Self {
        Self {
            ts: types.ts(),
            types,
            schema,
        }
    }

    #[must_use]
    pub fn generate_docs(&self, docs: &DocumentationRef) -> Option<Expression<'a>> {
        (!docs.is_empty()).then(|| self.ts.create_string_literal(&docs.lines().join("\n")))
    }

    #[must_use]
    pub fn generate_value_type(&self, shape: &TypeShape<'_>) -> Expression<'a> {
        let ts = self.ts;
        let kind = |name: &str| {
            (
                "kind",
                ts.create_member(ts.create_id(ts.import_runtime(VALUE_KIND_SYMBOL)), name),
            )
        };
        let declaration = |name: &str, type_name: &str| {
            ts.create_object(vec![
                kind(name),
                (
                    "resolve",
                    ts.create_thunk(ts.create_path(&self.types.map_declared_name(type_name))),
                ),
            ])
        };

        match shape {
            TypeShape::Bool => ts.create_object(vec![kind("Bool")]),
            TypeShape::Char => ts.create_object(vec![kind("Char")]),
            TypeShape::String(..) => ts.create_object(vec![kind("String")]),
            TypeShape::Bytes(_) => ts.create_object(vec![kind("Bytes")]),
            TypeShape::Number(..) => ts.create_object(vec![kind("Number")]),
            TypeShape::List(item, _) => {
                ts.create_object(vec![kind("List"), ("item", self.generate_value_type(item))])
            }
            TypeShape::Record { key, value, .. } => ts.create_object(vec![
                kind("Record"),
                ("key", self.generate_value_type(key)),
                ("value", self.generate_value_type(value)),
            ]),
            TypeShape::Nullable(inner) => ts.create_object(vec![
                kind("Nullable"),
                ("value", self.generate_value_type(inner)),
            ]),
            TypeShape::Struct(name) => declaration("Struct", name),
            TypeShape::Union(name) => declaration("Union", name),
            TypeShape::Enumeration(name) => declaration("Enumeration", name),
        }
    }

    #[must_use]
    pub fn generate_tags(&self, tags: &TagList) -> Expression<'a> {
        let ts = self.ts;

        ts.create_array_literal(
            tags.tags()
                .iter()
                .map(|tag| {
                    let mut properties = vec![("name", ts.create_string_literal(&tag.name))];

                    properties.extend(self.generate_tag_value(tag).map(|value| ("value", value)));

                    ts.create_object(properties)
                })
                .collect(),
        )
    }

    fn generate_tag_value(&self, tag: &Tag) -> Option<Expression<'a>> {
        let ty = self.schema.find_tag_declaration(&tag.name)?.ty.as_ref()?;

        self.generate_value(self.schema.resolve_tag_value(tag)?, ty)
    }

    fn generate_value(&self, value: Value, ty: &TypeRef) -> Option<Expression<'a>> {
        let ts = self.ts;

        Some(match (value, ty) {
            (Value::Struct(fields), _) => {
                let types = self
                    .schema
                    .resolve_struct(ty)
                    .map(|declaration| self.schema.resolve_struct_properties(declaration))
                    .unwrap_or_default();
                let names: Vec<String> = fields.iter().map(|(name, _)| name.clone()).collect();
                let values: Vec<Expression<'a>> = fields
                    .into_iter()
                    .map(|(name, value)| {
                        types
                            .iter()
                            .find(|field| field.name == name)
                            .and_then(|field| self.generate_value(value, field.ty.non_null()))
                            .unwrap_or_else(|| ts.create_null_literal())
                    })
                    .collect();

                ts.create_text_keyed_object(names.iter().map(String::as_str).zip(values).collect())
            }
            (
                Value::Integer(value),
                TypeRef::Number(NumberKind::U64 | NumberKind::I64 | NumberKind::Fixed64, _),
            ) => ts.create_bigint_literal(value),
            #[allow(clippy::cast_precision_loss)]
            (Value::Integer(value), _) => ts.create_number_literal(value as f64),
            (Value::Float(value), _) => ts.create_number_literal(value),
            (Value::Bool(value), _) => ts.create_boolean_literal(value),
            (Value::Text(text), _) => ts.create_string_literal(&text),
            (Value::Char(char), _) => ts.create_string_literal(&char.to_string()),

            (Value::Member { value, .. }, _) => ts.create_number_literal(value),
            (Value::Null, _) => return None,
            (Value::List(_) | Value::Record(_) | Value::StructDefaults, _) => {
                unreachable!("SchemaCheck verifies that tag values are literals or structs of them")
            }
        })
    }

    #[must_use]
    pub fn generate_field_metadata(&self, properties: &[&Field]) -> Expression<'a> {
        let ts = self.ts;

        ts.create_array_literal(
            properties
                .iter()
                .map(|field| {
                    let mut properties = vec![
                        ("name", ts.create_string_literal(&field.name)),
                        (
                            "property",
                            ts.create_string_literal(&field.name.to_property_name()),
                        ),
                        (
                            "type",
                            self.generate_value_type(&self.schema.resolve_shape(&field.ty)),
                        ),
                    ];

                    properties.extend(self.generate_docs(&field.docs).map(|docs| (DOCS, docs)));
                    properties.push((TAGS, self.generate_tags(&field.tags)));

                    ts.create_object(properties)
                })
                .collect(),
        )
    }

    #[must_use]
    pub fn generate_value_field_metadata(&self, shape: &TypeShape<'_>) -> Expression<'a> {
        let ts = self.ts;

        ts.create_array_literal(vec![ts.create_object(vec![
            ("name", ts.create_string_literal(VALUE_PROPERTY)),
            ("property", ts.create_string_literal(VALUE_PROPERTY)),
            ("type", self.generate_value_type(shape)),
            (TAGS, ts.create_array_literal(Vec::new())),
        ])])
    }

    #[must_use]
    pub fn generate_static_members(
        &self,
        docs: &DocumentationRef,
        tags: &TagList,
        fields: Expression<'a>,
        has_override_modifier: bool,
    ) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let modifiers = ClassMemberModifiers::STATIC_READONLY.with_override(has_override_modifier);
        let mut static_members: Vec<ClassElement<'a>> = self
            .generate_docs(docs)
            .map(|docs| {
                ts.create_property(
                    SPAN,
                    DOCS,
                    Some(ts.create_string_type()),
                    Some(docs),
                    modifiers,
                )
            })
            .into_iter()
            .collect();

        static_members.extend([
            ts.create_property(
                SPAN,
                TAGS,
                Some(self.generate_list_type(TAG_SYMBOL)),
                Some(self.generate_tags(tags)),
                modifiers,
            ),
            ts.create_property(
                SPAN,
                FIELDS,
                Some(self.generate_list_type(FIELD_METADATA_SYMBOL)),
                Some(fields),
                modifiers,
            ),
        ]);

        static_members
    }

    #[must_use]
    pub fn generate_list_type(&self, item: RuntimeSymbol) -> TSType<'a> {
        let ts = self.ts;

        ts.create_global_type(
            "ReadonlyArray",
            vec![ts.create_type(ts.import_runtime(item), Vec::new())],
        )
    }
}
