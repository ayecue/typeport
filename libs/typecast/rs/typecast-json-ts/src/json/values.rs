use oxc_ast::ast::Expression;
use typedef_schema::{Import, NumberKind, TypeRef, TypeShape};
use typedef_ts::RuntimeSymbol;

use super::{JsonCodec, TYPECAST_JSON};

const JSON_VALUE: RuntimeSymbol = RuntimeSymbol::new_value(TYPECAST_JSON, "JsonValue");

impl<'a> JsonCodec<'_, 'a> {
    pub(super) fn map_field_codec(&self, ty: &TypeRef) -> Expression<'a> {
        let ts = self.ts;
        let codec = self.map_codec(&self.schema.resolve_shape(ty));

        match self.import_minors.find(ty) {
            None => codec,
            Some(minors) => ts.create_method_call(
                ts.create_id(ts.import_runtime(JSON_VALUE)),
                "createImport",
                vec![
                    codec,
                    ts.create_array_literal(
                        minors
                            .iter()
                            .map(|minor| ts.create_number_literal(*minor))
                            .collect(),
                    ),
                ],
            ),
        }
    }

    pub(super) fn map_codec(&self, shape: &TypeShape<'_>) -> Expression<'a> {
        let ts = self.ts;
        let create_value_member =
            |name: &str| ts.create_member(ts.create_id(ts.import_runtime(JSON_VALUE)), name);
        let call = |name: &str, arguments: Vec<Expression<'a>>| {
            ts.create_method_call(ts.create_id(ts.import_runtime(JSON_VALUE)), name, arguments)
        };
        let create_length_check = |codec: Expression<'a>, arguments: Vec<Expression<'a>>| {
            call(
                "createLengthCheck",
                [codec].into_iter().chain(arguments).collect(),
            )
        };

        match shape {
            TypeShape::Bool => create_value_member("bool"),
            TypeShape::Char => create_value_member("char"),
            TypeShape::String(_, requirements) if requirements.is_any() => {
                create_value_member("string")
            }
            TypeShape::String(_, requirements) => create_length_check(
                create_value_member("string"),
                self.requirements.create_string_arguments(requirements),
            ),
            TypeShape::Bytes(length) if length.is_any() => create_value_member("bytes"),
            TypeShape::Bytes(length) => create_length_check(
                create_value_member("bytes"),
                self.requirements.create_length_arguments(*length),
            ),
            TypeShape::Number(kind, _) => {
                let codec = create_value_member(Self::map_number_codec_name(*kind));

                match self.requirements.create_bound_arguments(shape) {
                    Some(bounds) => call(
                        "createRangeCheck",
                        [codec].into_iter().chain(bounds).collect(),
                    ),
                    None => codec,
                }
            }
            TypeShape::List(item, length) => {
                let codec = call("createList", vec![self.map_codec(item)]);

                if length.is_any() {
                    codec
                } else {
                    create_length_check(codec, self.requirements.create_length_arguments(*length))
                }
            }
            TypeShape::Record {
                key,
                value: value_shape,
                length,
            } => {
                let factory_method = match **key {
                    TypeShape::Enumeration(_) => "createMap",
                    _ => "createRecord",
                };
                let codec = call(
                    factory_method,
                    vec![self.map_codec(key), self.map_codec(value_shape)],
                );

                if length.is_any() {
                    codec
                } else {
                    create_length_check(codec, self.requirements.create_length_arguments(*length))
                }
            }
            TypeShape::Nullable(inner) => call("createNullable", vec![self.map_codec(inner)]),
            TypeShape::Struct(name) | TypeShape::Union(name) => call(
                "createDeclaredCodec",
                vec![ts.create_thunk(ts.create_path(&ts.resolve_declared_name(name)))],
            ),
            TypeShape::Enumeration(name) => call(
                "createEnumeration",
                vec![
                    ts.create_string_literal(Import::strip_alias(name)),
                    ts.create_thunk(ts.create_path(&ts.resolve_declared_name(name))),
                ],
            ),
        }
    }

    fn map_number_codec_name(kind: NumberKind) -> &'static str {
        match kind {
            NumberKind::U8 => "u8",
            NumberKind::U16 => "u16",
            NumberKind::U32 | NumberKind::Fixed32 => "u32",
            NumberKind::U64 | NumberKind::Fixed64 => "u64",
            NumberKind::I8 => "i8",
            NumberKind::I16 => "i16",
            NumberKind::I32 => "i32",
            NumberKind::I64 => "i64",
            NumberKind::F32 => "f32",
            NumberKind::F64 => "f64",
        }
    }
}
