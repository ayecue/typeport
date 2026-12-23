use super::{
    Length, NumberKind, Range, Schema, StringEncoding, StringRequirements, TypeKind, TypeRef,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeShape<'d> {
    Bool,
    /// One code point.
    Char,
    String(StringEncoding, &'d StringRequirements),
    Bytes(Length),
    Number(NumberKind, &'d Range),
    List(Box<Self>, Length),
    Record {
        key: Box<Self>,
        value: Box<Self>,
        length: Length,
    },
    Nullable(Box<Self>),
    Struct(&'d str),
    Union(&'d str),
    Enumeration(&'d str),
}

impl<'d> TypeShape<'d> {
    pub(crate) fn resolve(schema: &'d Schema, ty: &'d TypeRef) -> Self {
        match ty {
            TypeRef::Bool => Self::Bool,
            TypeRef::Char => Self::Char,
            TypeRef::String(encoding, requirements) => Self::String(*encoding, requirements),
            TypeRef::Bytes(length) => Self::Bytes(*length),
            TypeRef::Number(kind, bounds) => Self::Number(*kind, bounds),
            TypeRef::List(item, length) => {
                Self::List(Box::new(Self::resolve(schema, item)), *length)
            }
            TypeRef::Record { key, value, length } => Self::Record {
                key: Box::new(Self::resolve(schema, key)),
                value: Box::new(Self::resolve(schema, value)),
                length: *length,
            },
            TypeRef::Nullable(inner) => Self::Nullable(Box::new(Self::resolve(schema, inner))),
            TypeRef::Declaration(name) => match schema.find_declaration(name).map(|it| &it.kind) {
                Some(TypeKind::Union(_)) => Self::Union(name),
                Some(TypeKind::Enumeration(_)) => Self::Enumeration(name),
                Some(TypeKind::Struct { .. }) | None => Self::Struct(name),
            },
        }
    }

    #[must_use]
    pub fn non_null(&self) -> &Self {
        match self {
            Self::Nullable(inner) => inner,
            _ => self,
        }
    }

    #[must_use]
    pub fn has_requirements(&self) -> bool {
        match self {
            Self::Bool | Self::Char | Self::Struct(_) | Self::Union(_) | Self::Enumeration(_) => {
                false
            }
            Self::String(_, requirements) => !requirements.is_any(),
            Self::Bytes(length) => !length.is_any(),
            Self::Number(_, bounds) => !bounds.is_any(),
            Self::List(item, length) => !length.is_any() || item.has_requirements(),
            Self::Record { key, value, length } => {
                !length.is_any() || key.has_requirements() || value.has_requirements()
            }
            Self::Nullable(inner) => inner.has_requirements(),
        }
    }

    #[must_use]
    pub fn declared_name(&self) -> Option<&'d str> {
        match self {
            Self::Struct(name) | Self::Union(name) | Self::Enumeration(name) => Some(name),
            _ => None,
        }
    }
}
