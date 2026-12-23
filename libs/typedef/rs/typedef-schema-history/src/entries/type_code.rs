use serde_json::{Value as Json, json};
use typedef_schema_definition::{
    Length, NumberKind, Range, StringEncoding, StringRequirements, TypeRef,
};

const BOOL: u64 = 0;
const CHAR: u64 = 1;
const STRING: u64 = 2;
const BYTES: u64 = 3;
const NUMBER: u64 = 4;
const LIST: u64 = 5;
const RECORD: u64 = 6;
const NULLABLE: u64 = 7;
const DECLARATION: u64 = 8;
// Older readers must reject this layout instead of interpreting it as UTF-8.
const STRING_UTF16_LE: u64 = 9;

/// A JSON array headed by the type's code.
pub struct TypeCode;

impl TypeCode {
    #[must_use]
    pub fn encode(ty: &TypeRef) -> Json {
        match ty {
            TypeRef::Bool => json!([BOOL]),
            TypeRef::Char => json!([CHAR]),
            TypeRef::String(encoding, requirements) => json!([
                match encoding {
                    StringEncoding::Utf8 => STRING,
                    StringEncoding::Utf16Le => STRING_UTF16_LE,
                },
                requirements.length.min,
                requirements.length.max,
                requirements.pattern
            ]),
            TypeRef::Bytes(length) => json!([BYTES, length.min, length.max]),
            TypeRef::Number(kind, range) => json!([NUMBER, kind.keyword(), range.min, range.max]),
            TypeRef::List(item, length) => {
                json!([LIST, Self::encode(item), length.min, length.max])
            }
            TypeRef::Record { key, value, length } => json!([
                RECORD,
                Self::encode(key),
                Self::encode(value),
                length.min,
                length.max
            ]),
            TypeRef::Nullable(inner) => json!([NULLABLE, Self::encode(inner)]),
            TypeRef::Declaration(name) => json!([DECLARATION, name]),
        }
    }

    #[must_use]
    pub fn decode(json: &Json) -> Option<TypeRef> {
        let items = json.as_array()?;
        let item = |index: usize| items.get(index).unwrap_or(&Json::Null);
        let length = |index: usize| -> Option<Length> {
            Some(Length {
                min: u32::try_from(item(index).as_u64()?).ok()?,
                max: Self::decode_bound(item(index + 1)).ok()?,
            })
        };

        Some(match items.first()?.as_u64()? {
            BOOL => TypeRef::Bool,
            CHAR => TypeRef::Char,
            code @ (STRING | STRING_UTF16_LE) => TypeRef::String(
                if code == STRING {
                    StringEncoding::Utf8
                } else {
                    StringEncoding::Utf16Le
                },
                StringRequirements {
                    length: length(1)?,
                    pattern: Self::decode_text(item(3)).ok()?,
                },
            ),
            BYTES => TypeRef::Bytes(length(1)?),
            NUMBER => TypeRef::Number(
                NumberKind::from_keyword(item(1).as_str()?)?,
                Range {
                    min: Self::decode_text(item(2)).ok()?,
                    max: Self::decode_text(item(3)).ok()?,
                },
            ),
            LIST => TypeRef::List(Box::new(Self::decode(item(1))?), length(2)?),
            RECORD => TypeRef::Record {
                key: Box::new(Self::decode(item(1))?),
                value: Box::new(Self::decode(item(2))?),
                length: length(3)?,
            },
            NULLABLE => TypeRef::Nullable(Box::new(Self::decode(item(1))?)),
            DECLARATION => TypeRef::Declaration(item(1).as_str()?.to_owned()),
            _ => return None,
        })
    }

    fn decode_bound(json: &Json) -> Result<Option<u32>, ()> {
        match json {
            Json::Null => Ok(None),
            json => json
                .as_u64()
                .and_then(|bound| u32::try_from(bound).ok())
                .map(Some)
                .ok_or(()),
        }
    }

    fn decode_text(json: &Json) -> Result<Option<String>, ()> {
        match json {
            Json::Null => Ok(None),
            Json::String(text) => Ok(Some(text.clone())),
            _ => Err(()),
        }
    }
}
