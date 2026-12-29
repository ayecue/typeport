use oxc_ast::ast::{ClassElement, Expression};
use oxc_span::SPAN;
use typedef_schema::{Field, FillSource, TypeKind, TypeRef};
use typedef_ts::{ClassMemberModifiers, RuntimeSymbol, TsName, TsTypeMapper};

use super::{JSON_FIELDS, JsonCodec, TYPECAST_JSON};

const JSON_FIELD_ENTRY: RuntimeSymbol =
    RuntimeSymbol::new_type_only(TYPECAST_JSON, "JsonFieldEntry");

impl<'a> JsonCodec<'_, 'a> {
    pub(super) fn generate_json_fields(&self, fields: &[&Field]) -> ClassElement<'a> {
        let ts = self.ts;
        let entries = fields
            .iter()
            .map(|field| self.generate_json_field(fields, field))
            .collect();

        ts.create_property(
            SPAN,
            JSON_FIELDS,
            Some(ts.create_global_type(
                "ReadonlyArray",
                vec![ts.create_type(ts.import_runtime(JSON_FIELD_ENTRY), Vec::new())],
            )),
            Some(ts.create_array_literal(entries)),
            ClassMemberModifiers::STATIC_READONLY,
        )
    }

    fn generate_json_field(&self, fields: &[&Field], field: &Field) -> Expression<'a> {
        let ts = self.ts;
        let property = field.name.to_property_name();
        let key = field.to_json_key();
        let mut entries = vec![("property", ts.create_string_literal(&property))];

        if key != property {
            entries.push(("key", ts.create_string_literal(&key)));
        }

        if let Some(previous_key) = field.to_json_previous_key() {
            entries.push(("previousKey", ts.create_string_literal(&previous_key)));
        }

        match (&field.ty, field.flatten) {
            (TypeRef::Declaration(name), true)
                if matches!(
                    self.schema
                        .find_declaration(name)
                        .map(|declaration| &declaration.kind),
                    Some(TypeKind::Struct { .. })
                ) =>
            {
                entries.push((
                    "flatten",
                    ts.create_thunk(ts.create_path(&ts.resolve_declared_name(name))),
                ));
            }
            _ => {
                entries.push(("codec", self.map_field_codec(&field.ty)));

                if !field.optional && self.schema.resolve_default(field).is_none() {
                    entries.push(("mandatory", ts.create_boolean_literal(true)));
                }
            }
        }

        if let Some(fill) = &field.fill {
            entries.push(("fill", self.generate_json_fill(fields, field, fill)));
        }

        if let minor @ 1.. = self.additions.resolve_field_minor(field) {
            entries.push(("addedMinor", ts.create_number_literal(minor)));
        }

        ts.create_object(entries)
    }

    fn generate_json_fill(
        &self,
        fields: &[&Field],
        field: &Field,
        fill: &FillSource,
    ) -> Expression<'a> {
        let ts = self.ts;
        let shape = self.schema.resolve_shape(&field.ty);
        let map_literal = |literal| {
            let value = self
                .schema
                .resolve_value(literal, &field.ty)
                .expect("a fill literal has the field's type");

            TsTypeMapper::new(ts).map_value(&value, &shape)
        };

        match fill {
            FillSource::Constant(literal) => {
                ts.create_object(vec![("constant", map_literal(literal))])
            }
            FillSource::Copy(source) => ts.create_object(vec![(
                "copy",
                ts.create_string_literal(&source.to_property_name()),
            )]),
            FillSource::Map {
                field: source,
                values,
            } => {
                let source_field = fields
                    .iter()
                    .copied()
                    .find(|candidate| candidate.name == *source)
                    .expect("a fill source is a field of the same struct");
                let source_shape = self.schema.resolve_shape(&source_field.ty);
                let values = values
                    .iter()
                    .map(|(from, to)| {
                        let from = self
                            .schema
                            .resolve_value(from, &source_field.ty)
                            .expect("a map key has the source field's type");

                        ts.create_array_literal(vec![
                            TsTypeMapper::new(ts).map_value(&from, &source_shape),
                            map_literal(to),
                        ])
                    })
                    .collect();

                ts.create_object(vec![
                    ("map", ts.create_string_literal(&source.to_property_name())),
                    ("values", ts.create_array_literal(values)),
                ])
            }
        }
    }
}
