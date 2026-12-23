use std::num::{ParseFloatError, ParseIntError};

use super::{
    DocumentationRef, Field, Length, Member, NumberKind, Range, Schema, Span, TypeKind, TypeOrigin,
    TypeRef,
};
use crate::pattern::{PatternError, PatternTable};

#[derive(Debug, thiserror::Error)]
pub enum LiteralError {
    #[error("the constant `{name}` is not of type {ty}")]
    ConstantType { name: String, ty: String },
    #[error("expected a single character")]
    Character,
    #[error("expected a value of type {ty}")]
    Type { ty: String },
    #[error("expected a number")]
    Float(#[source] ParseFloatError),
    #[error("the number is outside the range of f32")]
    FloatRange,
    #[error("expected an integer")]
    Integer(#[source] ParseIntError),
    #[error("the number is outside the range of {}", kind.keyword())]
    Range { kind: NumberKind },
    #[error("`{member}` is neither a constant nor a member of an enumeration")]
    Enumeration { enumeration: String, member: String },
    #[error("`{enumeration}` has no member `{member}`")]
    Member { enumeration: String, member: String },
    #[error("{source} (bound `{digits}`)")]
    Bound {
        digits: String,
        #[source]
        source: Box<LiteralError>,
    },
    #[error("the minimum is greater than the maximum")]
    BoundOrder,
    #[error("the text is {length} bytes long, but the allowed length is {requirement}")]
    Length { length: usize, requirement: Length },
    #[error("invalid pattern: {0}")]
    Pattern(#[from] PatternError),
    #[error("the text doesn't match the pattern `{pattern}`")]
    PatternMatch { pattern: String },
    #[error("the value is outside the allowed range")]
    Bounds,
    #[error("the list has {count} items, but the allowed count is {requirement}")]
    ItemCount { count: usize, requirement: Length },
    #[error("the record has {count} entries, but the allowed count is {requirement}")]
    EntryCount { count: usize, requirement: Length },
    #[error("the key {key} appears twice")]
    DuplicateKey { key: String },
    #[error(
        "`{{}}` is the defaults of `{name}`, but its field `{field}` has no default and isn't optional"
    )]
    StructDefaults { name: String, field: String },
    #[error(
        "a default of `{name}` is `{{}}`, the defaults of its fields; field values are written in tags only"
    )]
    StructEntries { name: String },
    #[error("`{name}` has no field `{field}`")]
    StructField { name: String, field: String },
    #[error("expected a field name of `{name}`")]
    StructKey { name: String },
    #[error("the field `{field}` of `{name}` has no default, so it needs a value")]
    StructMissing { name: String, field: String },
    #[error("{source} (field `{field}`)")]
    FieldValue {
        field: String,
        #[source]
        source: Box<LiteralError>,
    },
    #[error("{source} (item {index})")]
    Item {
        index: usize,
        #[source]
        source: Box<LiteralError>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    Bool(bool),
    Number(String),
    Text(String),
    Null,
    Name(String),
    List(Vec<Literal>),
    /// `{ key: value, ... }`, keyed by texts or enumeration members.
    Map(Vec<(Literal, Literal)>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Integer(i128),
    Float(f64),
    Text(String),
    Char(char),
    Null,
    Member {
        name: String,
        value: u32,
    },
    List(Vec<Value>),
    /// Key-value entries in their order in the literal.
    Record(Vec<(Value, Value)>),
    /// `{}` for a struct: the struct with the default of each field.
    StructDefaults,
    Struct(Vec<(String, Value)>),
}

impl Value {
    fn compare(left: &Self, right: &Self) -> std::cmp::Ordering {
        match (left, right) {
            (Self::Integer(left), Self::Integer(right)) => left.cmp(right),
            (Self::Float(left), Self::Float(right)) => left.total_cmp(right),
            _ => std::cmp::Ordering::Equal,
        }
    }

    fn format_key(&self) -> String {
        match self {
            Self::Text(text) => format!("\"{text}\""),
            Self::Member { name, .. } => name.clone(),
            _ => self.to_canonical(),
        }
    }

    #[must_use]
    pub fn to_canonical(&self) -> String {
        match self {
            Self::Bool(value) => format!("b{}", u8::from(*value)),
            Self::Integer(value) => format!("i{value}"),
            Self::Float(value) => format!("f{value:?}"),
            Self::Text(value) => format!("t{value}"),
            Self::Char(value) => format!("c{value}"),
            Self::Null => "n".to_owned(),
            Self::Member { value, .. } => format!("m{value}"),
            Self::List(items) => {
                let items: String = items.iter().map(Self::to_framed_canonical).collect();

                format!("l[{items}]")
            }
            Self::Record(entries) => {
                let mut text = String::from("r{");

                for (key, value) in entries {
                    text.push_str(&Self::to_framed_canonical(key));
                    text.push_str(&Self::to_framed_canonical(value));
                }

                text.push('}');

                text
            }
            Self::StructDefaults => "s{}".to_owned(),
            Self::Struct(fields) => {
                let mut text = String::from("s{");

                for (name, value) in fields {
                    text.push_str(&Self::to_framed_canonical(&Self::Text(name.clone())));
                    text.push_str(&Self::to_framed_canonical(value));
                }

                text.push('}');

                text
            }
        }
    }

    /// The canonical text of `value` after its length in bytes, so the items of a list or record can't run together.
    fn to_framed_canonical(value: &Self) -> String {
        let text = value.to_canonical();

        format!("{}:{text}", text.len())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constant {
    pub docs: DocumentationRef,
    pub name: String,
    pub ty: TypeRef,
    pub value: Literal,
    pub origin: Option<TypeOrigin>,
    pub span: Span,
}

impl Schema {
    pub fn resolve_value(&self, literal: &Literal, ty: &TypeRef) -> Result<Value, LiteralError> {
        if let Literal::Name(name) = literal
            && let Some(constant) = self.find_constant(name)
        {
            if !constant.ty.is_same_type(ty) && !constant.ty.is_same_type(ty.non_null()) {
                return Err(LiteralError::ConstantType {
                    name: name.clone(),
                    ty: ty.keyword(),
                });
            }

            return self.resolve_value(&constant.value, ty);
        }

        let value = match (ty, literal) {
            (TypeRef::Nullable(_), Literal::Null) => return Ok(Value::Null),
            (TypeRef::Nullable(inner), _) => return self.resolve_value(literal, inner),
            (TypeRef::Bool, Literal::Bool(value)) => Ok(Value::Bool(*value)),
            (TypeRef::String(..), Literal::Text(text)) => Ok(Value::Text(text.clone())),
            (TypeRef::Char, Literal::Text(text)) => {
                let mut chars = text.chars();

                match (chars.next(), chars.next()) {
                    (Some(char), None) => Ok(Value::Char(char)),
                    _ => Err(LiteralError::Character),
                }
            }
            (TypeRef::Number(kind, _), Literal::Number(digits)) => {
                Self::resolve_number(*kind, digits)
            }
            (TypeRef::Declaration(name), Literal::Name(member)) => {
                self.resolve_member(name, member)
            }
            (TypeRef::Declaration(name), Literal::Map(entries))
                if self.resolve_struct(ty).is_some() =>
            {
                self.resolve_struct_value(name, entries)
            }
            (TypeRef::List(item, _), Literal::List(items)) => items
                .iter()
                .enumerate()
                .map(|(index, literal)| {
                    self.resolve_value(literal, item)
                        .map_err(|source| LiteralError::Item {
                            index,
                            source: Box::new(source),
                        })
                })
                .collect::<Result<_, _>>()
                .map(Value::List),
            (TypeRef::Record { key, value, .. }, Literal::Map(entries)) => {
                self.resolve_entries(entries, key, value)
            }
            _ => Err(LiteralError::Type { ty: ty.keyword() }),
        }?;

        Self::require(ty, &value)?;

        Ok(value)
    }

    pub fn resolve_bounds(
        kind: NumberKind,
        bounds: &Range,
    ) -> Result<(Option<Value>, Option<Value>), LiteralError> {
        let resolve = |digits: &Option<String>| {
            digits
                .as_deref()
                .map(|digits| {
                    Self::resolve_number(kind, digits).map_err(|source| LiteralError::Bound {
                        digits: digits.to_owned(),
                        source: Box::new(source),
                    })
                })
                .transpose()
        };
        let (min, max) = (resolve(&bounds.min)?, resolve(&bounds.max)?);

        if let (Some(min), Some(max)) = (&min, &max)
            && Value::compare(min, max).is_gt()
        {
            return Err(LiteralError::BoundOrder);
        }

        Ok((min, max))
    }

    fn resolve_struct_value(
        &self,
        name: &str,
        entries: &[(Literal, Literal)],
    ) -> Result<Value, LiteralError> {
        let declaration = self
            .find_declaration(name)
            .expect("`resolve_struct` found the struct");
        let fields = self.resolve_struct_properties(declaration);

        if entries.is_empty() {
            return match fields
                .into_iter()
                .find(|field| !field.optional && field.default.is_none())
            {
                Some(field) => Err(LiteralError::StructDefaults {
                    name: name.to_owned(),
                    field: field.name.clone(),
                }),
                None => Ok(Value::StructDefaults),
            };
        }

        let mut arguments: Vec<(&str, &Literal)> = Vec::new();

        for (key, value) in entries {
            let Literal::Name(field) = key else {
                return Err(LiteralError::StructKey {
                    name: name.to_owned(),
                });
            };

            if !fields.iter().any(|candidate| candidate.name == *field) {
                return Err(LiteralError::StructField {
                    name: name.to_owned(),
                    field: field.clone(),
                });
            }

            if arguments.iter().any(|(other, _)| other == field) {
                return Err(LiteralError::DuplicateKey { key: field.clone() });
            }

            arguments.push((field, value));
        }

        fields
            .into_iter()
            .map(|field| {
                let literal = match arguments.iter().find(|(other, _)| *other == field.name) {
                    Some((_, literal)) => *literal,
                    None if field.optional => &Literal::Null,
                    None => field
                        .default
                        .as_ref()
                        .ok_or_else(|| LiteralError::StructMissing {
                            name: name.to_owned(),
                            field: field.name.clone(),
                        })?,
                };
                let value = self.resolve_value(literal, &field.ty).map_err(|source| {
                    LiteralError::FieldValue {
                        field: field.name.clone(),
                        source: Box::new(source),
                    }
                })?;

                Ok((field.name.clone(), value))
            })
            .collect::<Result<_, _>>()
            .map(Value::Struct)
    }

    fn resolve_entries(
        &self,
        entries: &[(Literal, Literal)],
        key: &TypeRef,
        value: &TypeRef,
    ) -> Result<Value, LiteralError> {
        let mut values: Vec<(Value, Value)> = Vec::new();

        for (index, (key_literal, value_literal)) in entries.iter().enumerate() {
            let item = |source| LiteralError::Item {
                index,
                source: Box::new(source),
            };
            let key_value = self.resolve_value(key_literal, key).map_err(item)?;

            if values.iter().any(|(other, _)| *other == key_value) {
                return Err(LiteralError::DuplicateKey {
                    key: key_value.format_key(),
                });
            }

            let entry_value = self.resolve_value(value_literal, value).map_err(item)?;

            values.push((key_value, entry_value));
        }

        Ok(Value::Record(values))
    }

    fn require(ty: &TypeRef, value: &Value) -> Result<(), LiteralError> {
        match (ty, value) {
            (TypeRef::List(_, length), Value::List(items))
                if !length.contains(items.len() as u64) =>
            {
                Err(LiteralError::ItemCount {
                    count: items.len(),
                    requirement: *length,
                })
            }
            (TypeRef::Record { length, .. }, Value::Record(entries))
                if !length.contains(entries.len() as u64) =>
            {
                Err(LiteralError::EntryCount {
                    count: entries.len(),
                    requirement: *length,
                })
            }
            (TypeRef::String(_, requirements), Value::Text(text)) => {
                let length = requirements.length;

                if !length.contains(text.len() as u64) {
                    return Err(LiteralError::Length {
                        length: text.len(),
                        requirement: length,
                    });
                }

                if let Some(pattern) = &requirements.pattern
                    && !PatternTable::compile(pattern)?.matches(text.as_bytes())
                {
                    return Err(LiteralError::PatternMatch {
                        pattern: pattern.clone(),
                    });
                }

                Ok(())
            }
            (TypeRef::Number(kind, bounds), value) => {
                let (min, max) = Self::resolve_bounds(*kind, bounds)?;

                if min.is_some_and(|min| Value::compare(value, &min).is_lt())
                    || max.is_some_and(|max| Value::compare(value, &max).is_gt())
                {
                    return Err(LiteralError::Bounds);
                }

                Ok(())
            }
            _ => Ok(()),
        }
    }

    #[must_use]
    pub fn resolve_default(&self, field: &Field) -> Option<Value> {
        self.resolve_value(field.default.as_ref()?, &field.ty).ok()
    }

    #[must_use]
    pub fn find_constant(&self, name: &str) -> Option<&Constant> {
        self.constants.iter().find(|constant| constant.name == name)
    }

    #[must_use]
    pub fn constants(&self) -> &[Constant] {
        &self.constants
    }

    pub fn constants_mut(&mut self) -> &mut [Constant] {
        &mut self.constants
    }

    fn resolve_number(kind: NumberKind, digits: &str) -> Result<Value, LiteralError> {
        if kind.is_float() {
            let value: f64 = digits.parse().map_err(LiteralError::Float)?;

            #[expect(
                clippy::cast_possible_truncation,
                reason = "rounding to f32 tells whether the value is within its range"
            )]
            let infinite_as_f32 = (value as f32).is_infinite();

            if kind == NumberKind::F32 && infinite_as_f32 {
                return Err(LiteralError::FloatRange);
            }

            return Ok(Value::Float(value));
        }

        let value: i128 = digits.parse().map_err(LiteralError::Integer)?;
        let (minimum, maximum) = kind.range();

        if value < minimum || value > maximum {
            return Err(LiteralError::Range { kind });
        }

        Ok(Value::Integer(value))
    }

    fn resolve_member(&self, enumeration: &str, member: &str) -> Result<Value, LiteralError> {
        let Some(TypeKind::Enumeration(members)) = self
            .find_declaration(enumeration)
            .map(|declaration| &declaration.kind)
        else {
            return Err(LiteralError::Enumeration {
                enumeration: enumeration.to_owned(),
                member: member.to_owned(),
            });
        };

        Member::resolve_values(members)
            .find(|(_, declaration)| declaration.name == member)
            .map(|(value, declaration)| Value::Member {
                name: declaration.name.clone(),
                value,
            })
            .ok_or_else(|| LiteralError::Member {
                enumeration: enumeration.to_owned(),
                member: member.to_owned(),
            })
    }
}

impl NumberKind {
    fn range(self) -> (i128, i128) {
        match self {
            Self::U8 => (0, u8::MAX.into()),
            Self::U16 => (0, u16::MAX.into()),
            Self::U32 | Self::Fixed32 => (0, u32::MAX.into()),
            Self::U64 | Self::Fixed64 => (0, u64::MAX.into()),
            Self::I8 => (i8::MIN.into(), i8::MAX.into()),
            Self::I16 => (i16::MIN.into(), i16::MAX.into()),
            Self::I32 => (i32::MIN.into(), i32::MAX.into()),
            Self::I64 => (i64::MIN.into(), i64::MAX.into()),
            Self::F32 | Self::F64 => (i128::MIN, i128::MAX),
        }
    }
}

impl TypeRef {
    #[must_use]
    pub fn keyword(&self) -> String {
        match self {
            Self::Bool => "bool".to_owned(),
            Self::Char => "char".to_owned(),
            Self::String(encoding, _) => encoding.type_name().to_owned(),
            Self::Bytes(_) => "bytes".to_owned(),
            Self::Number(kind, _) => kind.keyword().to_owned(),
            Self::List(item, _) => format!("list<{}>", item.keyword()),
            Self::Record { key, value, .. } if key.is_any_string() => {
                format!("record<{}>", value.keyword())
            }
            Self::Record { key, value, .. } => {
                format!("record<{}, {}>", key.keyword(), value.keyword())
            }
            Self::Nullable(inner) => format!("{}?", inner.keyword()),
            Self::Declaration(name) => name.clone(),
        }
    }
}
