pub(crate) mod names;

use oxc_ast::ast::{Expression, TSType};
use typedef_schema::{Field, TypeShape, Value};

use crate::ast::Ts;

const RECORD: &str = "Record";
const READONLY_MAP: &str = "ReadonlyMap";
const MAP: &str = "Map";
const BYTES: &str = "Uint8Array";

pub struct TsTypeMapper<'t, 'a> {
    ts: &'t Ts<'a>,
    namespace: Option<&'t str>,
}

impl<'t, 'a> TsTypeMapper<'t, 'a> {
    #[must_use]
    pub fn new(ts: &'t Ts<'a>) -> Self {
        Self {
            ts,
            namespace: None,
        }
    }

    #[must_use]
    pub fn with_namespace(mut self, namespace: &'t str) -> Self {
        self.namespace = Some(namespace);

        self
    }

    #[must_use]
    pub fn ts(&self) -> &'t Ts<'a> {
        self.ts
    }

    #[must_use]
    pub fn map_declared_name(&self, name: &str) -> String {
        match self.namespace {
            Some(namespace) => format!("{namespace}.{name}"),
            None => self.ts.resolve_declared_name(name),
        }
    }

    #[must_use]
    pub fn map_type(&self, shape: &TypeShape<'_>) -> TSType<'a> {
        let ts = self.ts;

        match shape {
            TypeShape::Bool => ts.create_boolean_type(),
            TypeShape::Char | TypeShape::String(..) => ts.create_string_type(),
            TypeShape::Number(kind, _) if kind.is_64_bit_integer() => ts.create_bigint_type(),
            TypeShape::Number(..) => ts.create_number_type(),
            TypeShape::Bytes(_) => ts.create_global_type(BYTES, Vec::new()),
            TypeShape::List(item, _) => ts.create_array_type(self.map_type(item)),
            TypeShape::Record { key, value, .. } if matches!(**key, TypeShape::String(..)) => {
                ts.create_global_type(RECORD, vec![ts.create_string_type(), self.map_type(value)])
            }
            TypeShape::Record { key, value, .. } => {
                ts.create_global_type(READONLY_MAP, vec![self.map_type(key), self.map_type(value)])
            }
            TypeShape::Nullable(inner) => {
                ts.create_union_type(vec![self.map_type(inner), ts.create_null_type()])
            }
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                ts.create_type(&self.map_declared_name(name), Vec::new())
            }
        }
    }

    #[must_use]
    pub fn map_field_type(&self, field: &Field, shape: &TypeShape<'_>) -> TSType<'a> {
        let ty = self.map_type(shape);

        if field.optional {
            self.ts
                .create_union_type(vec![ty, self.ts.create_undefined_type()])
        } else {
            ty
        }
    }

    #[must_use]
    pub fn map_value(&self, value: &Value, shape: &TypeShape<'_>) -> Expression<'a> {
        let ts = self.ts;

        match (value, shape) {
            (Value::Null, _) => ts.create_null_literal(),
            (_, TypeShape::Nullable(inner)) => self.map_value(value, inner),
            (Value::Bool(value), _) => ts.create_boolean_literal(*value),
            (Value::Text(text), _) => ts.create_string_literal(text),
            (Value::Char(char), _) => ts.create_string_literal(&char.to_string()),
            (Value::Integer(value), TypeShape::Number(kind, _)) if kind.is_64_bit_integer() => {
                ts.create_bigint_literal(*value)
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "64-bit integers are bigints; other integers are exact JS numbers"
            )]
            (Value::Integer(value), _) => ts.create_number_literal(*value as f64),
            (Value::Float(value), _) => ts.create_number_literal(*value),
            (Value::Member { name, .. }, TypeShape::Enumeration(enumeration)) => {
                ts.create_path(&format!("{}.{name}", self.map_declared_name(enumeration)))
            }
            (Value::List(items), TypeShape::List(item, _)) => ts.create_array_literal(
                items
                    .iter()
                    .map(|value| self.map_value(value, item))
                    .collect(),
            ),
            (Value::Record(entries), TypeShape::Record { key, value, .. })
                if matches!(**key, TypeShape::String(..)) =>
            {
                ts.create_text_keyed_object(
                    entries
                        .iter()
                        .map(|(entry_key, entry_value)| {
                            let Value::Text(entry_key) = entry_key else {
                                unreachable!("SchemaCheck verifies that keys match their type");
                            };

                            (entry_key.as_str(), self.map_value(entry_value, value))
                        })
                        .collect(),
                )
            }
            (Value::Record(entries), TypeShape::Record { key, value, .. }) => ts.create_new(
                ts.create_global(MAP),
                vec![
                    ts.create_array_literal(
                        entries
                            .iter()
                            .map(|(entry_key, entry_value)| {
                                ts.create_array_literal(vec![
                                    self.map_value(entry_key, key),
                                    self.map_value(entry_value, value),
                                ])
                            })
                            .collect(),
                    ),
                ],
            ),
            (Value::StructDefaults, TypeShape::Struct(name)) => ts.create_new(
                ts.create_path(&self.map_declared_name(name)),
                vec![ts.create_object(Vec::new())],
            ),
            (
                Value::Member { .. }
                | Value::List(_)
                | Value::Record(_)
                | Value::StructDefaults
                | Value::Struct(_),
                _,
            ) => {
                unreachable!("SchemaCheck verifies that values match their types")
            }
        }
    }
}
