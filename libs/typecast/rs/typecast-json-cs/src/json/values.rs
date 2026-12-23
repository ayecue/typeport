use typecast_cs::CsRequirementBuilder;
use typedef_cs::{CsNumber, CsText, CsType};
use typedef_schema::{NumberKind, TypeRef, TypeShape};

use super::JsonCodec;

const JSON_VALUE: &str = "global::Typeport.Typecast.Json.Values.JsonValue";

const JSON_IMPORT_CODEC: &str = "global::Typeport.Typecast.Json.Values.JsonImportCodec";

impl JsonCodec<'_> {
    pub(super) fn map_field_codec(&self, ty: &TypeRef, shape: &TypeShape<'_>) -> String {
        let codec = self.map_codec(shape);

        match self.import_minors.find(ty) {
            None => codec,
            Some(minors) => format!(
                "new {JSON_IMPORT_CODEC}<{}>({codec}, {})",
                shape.to_cs_type(),
                minors
                    .iter()
                    .map(u16::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    pub(super) fn map_codec(&self, shape: &TypeShape<'_>) -> String {
        match shape {
            TypeShape::Bool => format!("{JSON_VALUE}.Bool"),
            TypeShape::Char => format!("{JSON_VALUE}.Char"),
            TypeShape::String(_, requirements) if requirements.is_any() => {
                format!("{JSON_VALUE}.String")
            }
            TypeShape::String(_, requirements) => Self::create_length_check(
                &format!("{JSON_VALUE}.String"),
                &self.requirements.create_string_arguments(requirements),
            ),
            TypeShape::Bytes(length) if length.is_any() => format!("{JSON_VALUE}.Bytes"),
            TypeShape::Bytes(length) => Self::create_length_check(
                &format!("{JSON_VALUE}.Bytes"),
                &CsRequirementBuilder::create_length_arguments(*length),
            ),
            TypeShape::Number(kind, _) => {
                let codec = format!("{JSON_VALUE}.{}", Self::map_number_codec_name(*kind));

                match CsRequirementBuilder::resolve_bounds(*kind, shape) {
                    Some((min, max)) => {
                        let ty = kind.to_cs_type();

                        format!(
                            "{JSON_VALUE}.CreateRangeCheck({codec}, ({ty})({min}), ({ty})({max}))"
                        )
                    }
                    None => codec,
                }
            }
            TypeShape::List(item, length) => {
                let codec = format!("{JSON_VALUE}.CreateList({})", self.map_codec(item));

                if length.is_any() {
                    codec
                } else {
                    Self::create_length_check(
                        &codec,
                        &CsRequirementBuilder::create_length_arguments(*length),
                    )
                }
            }
            TypeShape::Record { key, value, length } => {
                let codec = format!(
                    "{JSON_VALUE}.CreateRecord({}, {})",
                    self.map_key_codec(key),
                    self.map_codec(value)
                );

                if length.is_any() {
                    codec
                } else {
                    Self::create_length_check(
                        &codec,
                        &CsRequirementBuilder::create_length_arguments(*length),
                    )
                }
            }
            TypeShape::Nullable(inner) if inner.is_value_type() => {
                format!(
                    "{JSON_VALUE}.CreateNullableValue({})",
                    self.map_codec(inner)
                )
            }
            TypeShape::Nullable(inner) => {
                format!(
                    "{JSON_VALUE}.CreateNullableReference({})",
                    self.map_codec(inner)
                )
            }
            TypeShape::Struct(name) | TypeShape::Union(name) => {
                let codec = name.to_codec_class_name();

                format!(
                    "new global::Typeport.Typecast.Json.Values.JsonCodec<{}>({codec}.Write, {codec}.Read)",
                    name.to_pascal_name()
                )
            }
            TypeShape::Enumeration(name) => format!("{}.Json", name.to_codec_class_name()),
        }
    }

    fn map_key_codec(&self, shape: &TypeShape<'_>) -> String {
        match shape {
            TypeShape::String(_, requirements) if requirements.is_any() => {
                format!("{JSON_VALUE}.StringKey")
            }
            TypeShape::String(_, requirements) => format!(
                "new global::Typeport.Typecast.Json.Values.JsonStringKeyCodec({})",
                self.requirements.create_string_arguments(requirements)
            ),
            TypeShape::Enumeration(name) => format!("{}.Json", name.to_codec_class_name()),
            _ => unreachable!("record keys are strings or enumerations"),
        }
    }

    fn create_length_check(codec: &str, arguments: &str) -> String {
        format!("{JSON_VALUE}.CreateLengthCheck({codec}, {arguments})")
    }

    fn map_number_codec_name(kind: NumberKind) -> &'static str {
        match kind {
            NumberKind::U8 => "U8",
            NumberKind::U16 => "U16",
            NumberKind::U32 | NumberKind::Fixed32 => "U32",
            NumberKind::U64 | NumberKind::Fixed64 => "U64",
            NumberKind::I8 => "I8",
            NumberKind::I16 => "I16",
            NumberKind::I32 => "I32",
            NumberKind::I64 => "I64",
            NumberKind::F32 => "F32",
            NumberKind::F64 => "F64",
        }
    }
}
