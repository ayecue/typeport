use super::{FieldAccess, FieldMetadata, Tag};

#[derive(Clone)]
pub enum ValueRef<'a> {
    /// Also represents an absent optional field.
    Null,
    Bool(bool),
    Integer(i128),
    Float(f64),
    Char(char),
    Text(&'a str),
    Bytes(&'a [u8]),
    List(Vec<ValueRef<'a>>),
    Record(Vec<(&'a str, ValueRef<'a>)>),
    Struct(&'a dyn FieldAccess),
    Member {
        name: &'static str,
        value: u32,
        tags: &'static [Tag],
    },
    /// A single-field variant contains one unnamed value.
    Variant {
        name: &'static str,
        tags: &'static [Tag],
        fields: &'static [FieldMetadata],
        values: Vec<ValueRef<'a>>,
    },
}

impl std::fmt::Debug for ValueRef<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Null => formatter.write_str("Null"),
            Self::Bool(value) => formatter.debug_tuple("Bool").field(value).finish(),
            Self::Integer(value) => formatter.debug_tuple("Integer").field(value).finish(),
            Self::Float(value) => formatter.debug_tuple("Float").field(value).finish(),
            Self::Char(value) => formatter.debug_tuple("Char").field(value).finish(),
            Self::Text(value) => formatter.debug_tuple("Text").field(value).finish(),
            Self::Bytes(value) => formatter.debug_tuple("Bytes").field(value).finish(),
            Self::List(items) => formatter.debug_tuple("List").field(items).finish(),
            Self::Record(entries) => formatter.debug_tuple("Record").field(entries).finish(),
            Self::Struct(value) => {
                let mut map = formatter.debug_map();

                for field in value.fields() {
                    map.entry(&field.name, &value.find_field(field.name));
                }

                map.finish()
            }
            Self::Member { name, value, .. } => formatter
                .debug_tuple("Member")
                .field(name)
                .field(value)
                .finish(),
            Self::Variant { name, values, .. } => formatter
                .debug_tuple("Variant")
                .field(name)
                .field(values)
                .finish(),
        }
    }
}

impl<'a> ValueRef<'a> {
    #[must_use]
    pub fn integer(&self) -> Option<i128> {
        match self {
            Self::Integer(integer) => Some(*integer),
            Self::Member { value, .. } => Some(i128::from(*value)),
            _ => None,
        }
    }

    #[must_use]
    pub fn text(&self) -> Option<&'a str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
}
