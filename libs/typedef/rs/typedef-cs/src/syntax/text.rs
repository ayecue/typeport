use std::fmt::Write;

use typedef_schema::{Field, Name, NumberKind, TypeShape, Value};

use crate::declarations::owner::CsOwner;

const KEYWORDS: [&str; 77] = [
    "abstract",
    "as",
    "base",
    "bool",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "checked",
    "class",
    "const",
    "continue",
    "decimal",
    "default",
    "delegate",
    "do",
    "double",
    "else",
    "enum",
    "event",
    "explicit",
    "extern",
    "false",
    "finally",
    "fixed",
    "float",
    "for",
    "foreach",
    "goto",
    "if",
    "implicit",
    "in",
    "int",
    "interface",
    "internal",
    "is",
    "lock",
    "long",
    "namespace",
    "new",
    "null",
    "object",
    "operator",
    "out",
    "override",
    "params",
    "private",
    "protected",
    "public",
    "readonly",
    "ref",
    "return",
    "sbyte",
    "sealed",
    "short",
    "sizeof",
    "stackalloc",
    "static",
    "string",
    "struct",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "uint",
    "ulong",
    "unchecked",
    "unsafe",
    "ushort",
    "using",
    "virtual",
    "void",
    "volatile",
    "while",
];

const RESERVED_MEMBERS: [&str; 8] = [
    "StructType",
    "UnionType",
    "MessageType",
    "GetMessageType",
    "Equals",
    "GetHashCode",
    "ToString",
    "GetType",
];

const PROPERTY_SUFFIX: &str = "Field";

const CODEC_CLASS_SUFFIX: &str = "Codec";

pub trait CsText {
    fn to_pascal_name(&self) -> String;

    fn to_codec_class_name(&self) -> String;

    fn escape_keyword(&self) -> String;

    fn to_string_literal(&self) -> String;
}

impl CsText for str {
    fn to_pascal_name(&self) -> String {
        match self.split_once('.') {
            Some((alias, name)) => format!(
                "{}.{}",
                Name::from_snake(alias).to_pascal(),
                Name::from_pascal(name).to_pascal()
            ),
            None => Name::from_pascal(self).to_pascal(),
        }
    }

    fn to_codec_class_name(&self) -> String {
        format!("{}{CODEC_CLASS_SUFFIX}", self.to_pascal_name())
    }

    fn escape_keyword(&self) -> String {
        if KEYWORDS.contains(&self) {
            format!("@{self}")
        } else {
            self.to_owned()
        }
    }

    fn to_string_literal(&self) -> String {
        let mut literal = String::from("\"");

        for char in self.chars() {
            match char {
                '"' => literal.push_str("\\\""),
                '\\' => literal.push_str("\\\\"),
                '\n' => literal.push_str("\\n"),
                '\r' => literal.push_str("\\r"),
                '\t' => literal.push_str("\\t"),
                char if char.is_control() => {
                    let _ = write!(literal, "\\u{:04x}", u32::from(char));
                }
                char => literal.push(char),
            }
        }

        literal.push('"');

        literal
    }
}

pub trait CsFieldName {
    fn to_property_name(&self, owner: &str) -> String;

    fn to_parameter_name(&self) -> String;
}

impl CsFieldName for Field {
    fn to_property_name(&self, owner: &str) -> String {
        let name = Name::from_snake(&self.name).to_pascal();

        if name == owner || RESERVED_MEMBERS.contains(&name.as_str()) {
            name + PROPERTY_SUFFIX
        } else {
            name
        }
    }

    fn to_parameter_name(&self) -> String {
        Name::from_snake(&self.name).to_camel().escape_keyword()
    }
}

pub trait CsNumber {
    fn to_cs_type(self) -> &'static str;

    fn to_method_suffix(self) -> String;

    fn format_integer(self, value: i128) -> String;
}

impl CsNumber for NumberKind {
    fn to_cs_type(self) -> &'static str {
        match self {
            NumberKind::U8 => "byte",
            NumberKind::I8 => "sbyte",
            NumberKind::U16 => "ushort",
            NumberKind::I16 => "short",
            NumberKind::U32 | NumberKind::Fixed32 => "uint",
            NumberKind::I32 => "int",
            NumberKind::U64 | NumberKind::Fixed64 => "ulong",
            NumberKind::I64 => "long",
            NumberKind::F32 => "float",
            NumberKind::F64 => "double",
        }
    }

    fn to_method_suffix(self) -> String {
        let keyword = self.keyword();
        let mut chars = keyword.chars();

        chars.next().map_or_else(String::new, |first| {
            first.to_ascii_uppercase().to_string() + chars.as_str()
        })
    }

    fn format_integer(self, value: i128) -> String {
        match self {
            // A bare int literal widens the other operand of a C# conditional to int.
            NumberKind::U8 | NumberKind::I8 | NumberKind::U16 | NumberKind::I16 => {
                format!("({})({value})", self.to_cs_type())
            }
            NumberKind::U32 | NumberKind::Fixed32 => format!("{value}u"),
            NumberKind::U64 | NumberKind::Fixed64 => format!("{value}ul"),
            NumberKind::I64 if value == i128::from(i64::MIN) => "long.MinValue".to_owned(),
            NumberKind::I64 => format!("{value}L"),
            NumberKind::I32 if value == i128::from(i32::MIN) => "int.MinValue".to_owned(),
            NumberKind::F32 => format!("{value}f"),
            NumberKind::F64 => format!("{value}d"),
            NumberKind::I32 => value.to_string(),
        }
    }
}

pub trait CsType {
    fn to_cs_type(&self) -> String;

    /// C# `?` makes a value type `Nullable<T>`.
    fn is_value_type(&self) -> bool;
}

impl CsType for TypeShape<'_> {
    fn to_cs_type(&self) -> String {
        match self {
            TypeShape::Bool => "bool".to_owned(),
            TypeShape::Char => "int".to_owned(),
            TypeShape::String(..) => "string".to_owned(),
            TypeShape::Bytes(_) => "byte[]".to_owned(),
            TypeShape::Number(kind, _) => kind.to_cs_type().to_owned(),
            TypeShape::List(item, _) => format!(
                "global::System.Collections.Generic.IReadOnlyList<{}>",
                item.to_cs_type()
            ),
            TypeShape::Record { key, value, .. } => format!(
                "global::System.Collections.Generic.IReadOnlyDictionary<{}, {}>",
                key.to_cs_type(),
                value.to_cs_type()
            ),
            TypeShape::Nullable(inner) => format!("{}?", inner.to_cs_type()),
            TypeShape::Struct(name) | TypeShape::Union(name) | TypeShape::Enumeration(name) => {
                name.to_pascal_name()
            }
        }
    }

    fn is_value_type(&self) -> bool {
        matches!(
            self,
            TypeShape::Bool | TypeShape::Char | TypeShape::Number(..) | TypeShape::Enumeration(_)
        )
    }
}

pub trait CsLiteral {
    fn to_cs_literal(&self, shape: &TypeShape<'_>) -> String;

    fn to_cs_literal_in(&self, shape: &TypeShape<'_>, owner: &CsOwner) -> String;
}

impl CsLiteral for Value {
    fn to_cs_literal(&self, shape: &TypeShape<'_>) -> String {
        self.format_literal(shape, None)
    }

    fn to_cs_literal_in(&self, shape: &TypeShape<'_>, owner: &CsOwner) -> String {
        self.format_literal(shape, Some(owner))
    }
}

trait CsValueFormat {
    fn format_literal(&self, shape: &TypeShape<'_>, owner: Option<&CsOwner>) -> String;
}

impl CsValueFormat for Value {
    fn format_literal(&self, shape: &TypeShape<'_>, owner: Option<&CsOwner>) -> String {
        match (self, shape.non_null()) {
            (Value::Null, _) => "null".to_owned(),
            (Value::Bool(value), _) => value.to_string(),
            (Value::Char(value), _) => u32::from(*value).to_string(),
            (Value::Text(text), _) => text.to_string_literal(),
            (Value::Member { value, .. }, TypeShape::Enumeration(name))
                if owner.is_some_and(|owner| owner.hides_type(&name.to_pascal_name())) =>
            {
                format!("({}){value}u", name.to_pascal_name())
            }
            (Value::Member { name: member, .. }, TypeShape::Enumeration(name)) => {
                format!("{}.{}", name.to_pascal_name(), member.to_pascal_name())
            }
            (Value::Member { value, .. }, _) => value.to_string(),
            (Value::Integer(value), TypeShape::Number(kind, _)) => kind.format_integer(*value),
            (Value::Integer(value), _) => value.to_string(),
            (Value::Float(value), TypeShape::Number(NumberKind::F32, _)) => {
                format!("{}f", value.to_cs_literal())
            }
            (Value::Float(value), _) => value.to_cs_literal(),
            (Value::List(items), TypeShape::List(item, _)) if items.is_empty() => {
                format!("global::System.Array.Empty<{}>()", item.to_cs_type())
            }
            (Value::List(items), TypeShape::List(item, _)) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|value| value.format_literal(item, owner))
                    .collect();

                format!("new {}[] {{ {} }}", item.to_cs_type(), items.join(", "))
            }
            (Value::Record(entries), TypeShape::Record { key, value, .. }) => {
                let entries: Vec<String> = entries
                    .iter()
                    .map(|(entry_key, entry_value)| {
                        format!(
                            "[{}] = {}",
                            entry_key.format_literal(key, owner),
                            entry_value.format_literal(value, owner)
                        )
                    })
                    .collect();
                let dictionary = format!(
                    "new global::System.Collections.Generic.Dictionary<{}, {}>",
                    key.to_cs_type(),
                    value.to_cs_type()
                );

                if entries.is_empty() {
                    format!("{dictionary}()")
                } else {
                    format!("{dictionary} {{ {} }}", entries.join(", "))
                }
            }
            (Value::StructDefaults, TypeShape::Struct(name)) => {
                format!("new {}()", name.to_pascal_name())
            }
            (Value::List(_) | Value::Record(_) | Value::StructDefaults | Value::Struct(_), _) => {
                unreachable!("SchemaCheck verifies that values match their types")
            }
        }
    }
}

pub trait CsFloat {
    fn to_cs_literal(self) -> String;
}

impl CsFloat for f64 {
    fn to_cs_literal(self) -> String {
        if self.is_infinite() {
            return if self > 0.0 {
                "double.PositiveInfinity"
            } else {
                "double.NegativeInfinity"
            }
            .to_owned();
        }

        let text = format!("{self:?}");

        if text.contains(['.', 'e', 'E']) {
            text
        } else {
            format!("{text}.0")
        }
    }
}
