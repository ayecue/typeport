use super::{
    DocumentationRef, FieldId, JSON_NAME_TAG, KEBAB_CASE_TAG, LOWER_CASE_TAG, Length, Literal,
    MemberId, Range, Span, StringRequirements, TagList, TypeOrigin, VariantId,
};
use crate::Name;
use crate::migration::FillSource;

#[derive(Debug, Clone, PartialEq)]
pub struct TypeDeclaration {
    pub docs: DocumentationRef,
    pub tags: TagList,
    pub name: String,
    /// The name of the previous major's item it converts from and to, from the major's migration.
    pub previous_name: Option<String>,
    pub kind: TypeKind,
    /// For a generated overlay, the struct it overlays.
    pub overlay: Option<String>,
    pub origin: Option<TypeOrigin>,
    pub span: Span,
}

impl TypeDeclaration {
    /// The name decode error messages use for the type: the overlaid struct's name for an overlay, else its own.
    #[must_use]
    pub fn message_name(&self) -> &str {
        self.overlay.as_deref().unwrap_or(&self.name)
    }

    /// The text of its `@json_name`, else `name`, in kebab-case or lowercase under `@kebab_case` or `@lower_case`.
    #[must_use]
    pub fn to_item_text(&self, name: &str) -> String {
        if let Some(text) = self.find_item_json_name(name) {
            text.to_owned()
        } else if self.tags.has(KEBAB_CASE_TAG) {
            Name::from_pascal(name).to_kebab()
        } else if self.tags.has(LOWER_CASE_TAG) {
            Name::from_pascal(name).to_lower()
        } else {
            name.to_owned()
        }
    }

    #[must_use]
    pub fn has_custom_item_text(&self) -> bool {
        self.tags.has(KEBAB_CASE_TAG)
            || self.tags.has(LOWER_CASE_TAG)
            || self.item_tags().any(|tags| tags.has(JSON_NAME_TAG))
    }

    fn find_item_json_name(&self, name: &str) -> Option<&str> {
        let tags = match &self.kind {
            TypeKind::Enumeration(members) => {
                &members.iter().find(|member| member.name == name)?.tags
            }
            TypeKind::Union(variants) => {
                &variants.iter().find(|variant| variant.name == name)?.tags
            }
            TypeKind::Struct { .. } => return None,
        };

        match tags.find_all(JSON_NAME_TAG).next().map(|tag| &tag.value) {
            Some(Some(Literal::Text(text))) => Some(text),
            _ => None,
        }
    }

    fn item_tags(&self) -> impl Iterator<Item = &TagList> {
        let (members, variants) = match &self.kind {
            TypeKind::Enumeration(members) => (members.as_slice(), [].as_slice()),
            TypeKind::Union(variants) => ([].as_slice(), variants.as_slice()),
            TypeKind::Struct { .. } => ([].as_slice(), [].as_slice()),
        };

        members
            .iter()
            .map(|member| &member.tags)
            .chain(variants.iter().map(|variant| &variant.tags))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    /// The struct's own fields; `Schema::resolve_struct_fields` prepends those of the structs it extends.
    Struct {
        parent: Option<String>,
        fields: Vec<Field>,
    },
    Union(Vec<Variant>),
    Enumeration(Vec<Member>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub id: FieldId,
    pub docs: DocumentationRef,
    pub tags: TagList,
    pub name: String,
    /// Codec-neutral order within the containing struct or message.
    pub order: u32,
    /// The name of the previous major's item it converts from and to, from the major's migration.
    pub previous_name: Option<String>,
    pub optional: bool,
    /// The struct's fields are inline in the containing encoding.
    pub flatten: bool,
    pub ty: TypeRef,
    /// Default used when an older minor version omits this field.
    pub default: Option<Literal>,
    /// Gives the field its value when an older minor omits it, from the migration of the minor that adds it.
    pub fill: Option<FillSource>,
    /// For an item of an imported type, the minor of its schema that added it, which determines its layout.
    pub origin_minor: Option<u16>,
    pub span: Span,
}

impl Field {
    /// The text of its `@json_name`, else its name in camelCase.
    #[must_use]
    pub fn to_json_key(&self) -> String {
        match self
            .tags
            .find_all(JSON_NAME_TAG)
            .next()
            .map(|tag| &tag.value)
        {
            Some(Some(Literal::Text(key))) => key.clone(),
            _ => Name::from_snake(&self.name).to_camel(),
        }
    }

    /// The previous major's key, which readers also accept.
    #[must_use]
    pub fn to_json_previous_key(&self) -> Option<String> {
        self.previous_name
            .as_deref()
            .map(|name| Name::from_snake(name).to_camel())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub id: VariantId,
    pub docs: DocumentationRef,
    pub tags: TagList,
    pub name: String,
    /// Codec-neutral tag value.
    pub index: u32,
    /// The name of the previous major's item it converts from and to, from the major's migration.
    pub previous_name: Option<String>,
    pub payload: Payload,
    /// For an item of an imported type, the minor of its schema that added it, which determines its layout.
    pub origin_minor: Option<u16>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    Unit,
    Value(TypeRef),
    Fields(Vec<Field>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub id: MemberId,
    pub docs: DocumentationRef,
    pub tags: TagList,
    pub name: String,
    /// The name of the previous major's item it converts from and to, from the major's migration.
    pub previous_name: Option<String>,
    pub value: Option<u32>,
    /// For an item of an imported type, the minor of its schema that added it, which determines its layout.
    pub origin_minor: Option<u16>,
    pub span: Span,
}

impl Member {
    /// The explicit value, else the position.
    pub fn resolve_values(members: &[Self]) -> impl Iterator<Item = (u32, &Self)> {
        (0..)
            .zip(members)
            .map(|(position, member)| (member.value.unwrap_or(position), member))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum StringEncoding {
    #[default]
    Utf8,
    Utf16Le,
}

impl StringEncoding {
    #[must_use]
    pub fn type_name(self) -> &'static str {
        match self {
            Self::Utf8 => "string",
            Self::Utf16Le => "string<utf16le>",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TypeRef {
    Bool,
    Char,
    String(StringEncoding, StringRequirements),
    Bytes(Length),
    Number(NumberKind, Range),
    List(Box<TypeRef>, Length),
    /// Keys are `string` or an enumeration.
    Record {
        key: Box<TypeRef>,
        value: Box<TypeRef>,
        length: Length,
    },
    Nullable(Box<TypeRef>),
    Declaration(String),
}

impl TypeRef {
    /// Tests this value's inline encoding. Declared types have their own codecs.
    #[must_use]
    pub fn uses_utf16_le(&self) -> bool {
        match self {
            Self::String(encoding, _) => *encoding == StringEncoding::Utf16Le,
            Self::List(item, _) | Self::Nullable(item) => item.uses_utf16_le(),
            Self::Record { key, value, .. } => key.uses_utf16_le() || value.uses_utf16_le(),
            _ => false,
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
    pub fn is_nullable(&self) -> bool {
        matches!(self, Self::Nullable(_))
    }

    /// Whether a constant has the required value type, independent of wire encoding and bounds.
    #[must_use]
    pub fn is_same_type(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bool, Self::Bool)
            | (Self::Char, Self::Char)
            | (Self::String(..), Self::String(..))
            | (Self::Bytes(_), Self::Bytes(_)) => true,
            (Self::Number(kind, _), Self::Number(other, _)) => kind == other,
            (Self::List(item, _), Self::List(other, _))
            | (Self::Nullable(item), Self::Nullable(other)) => item.is_same_type(other),
            (
                Self::Record { key, value, .. },
                Self::Record {
                    key: other_key,
                    value: other_value,
                    ..
                },
            ) => key.is_same_type(other_key) && value.is_same_type(other_value),
            (Self::Declaration(name), Self::Declaration(other)) => name == other,
            _ => false,
        }
    }

    #[must_use]
    pub fn has_requirements(&self) -> bool {
        match self {
            Self::Bool | Self::Char | Self::Declaration(_) => false,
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

    /// The keyword `record<V>` abbreviates: a record with `string` keys of any length.
    #[must_use]
    pub fn is_any_string(&self) -> bool {
        matches!(self, Self::String(StringEncoding::Utf8, requirements) if requirements.is_any())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumberKind {
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    Fixed32,
    Fixed64,
}

impl NumberKind {
    pub const ALL: [Self; 12] = [
        Self::U8,
        Self::U16,
        Self::U32,
        Self::U64,
        Self::I8,
        Self::I16,
        Self::I32,
        Self::I64,
        Self::F32,
        Self::F64,
        Self::Fixed32,
        Self::Fixed64,
    ];

    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::F32 => "f32",
            Self::F64 => "f64",
            Self::Fixed32 => "fixed32",
            Self::Fixed64 => "fixed64",
        }
    }

    #[must_use]
    pub fn from_keyword(keyword: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.keyword() == keyword)
    }

    #[must_use]
    pub fn is_64_bit_integer(self) -> bool {
        matches!(self, Self::U64 | Self::I64 | Self::Fixed64)
    }

    #[must_use]
    pub fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }
}
