use std::fmt::{self, Write};

use super::TypeFingerprint;
use crate::model::{Field, Payload, Schema, TypeKind};

/// Detects a renamed released item, which the layout fingerprint ignores but the JSON codec doesn't.
#[derive(Default)]
pub struct NameFingerprint {
    text: String,
}

impl NameFingerprint {
    #[must_use]
    pub fn hash_schema(schema: &Schema) -> u32 {
        let mut fingerprint = Self::default();
        let _ = fingerprint.write_schema(schema);

        fingerprint.into_hash()
    }

    #[must_use]
    pub fn into_hash(self) -> u32 {
        TypeFingerprint::hash_fnv1a(self.text.as_bytes())
    }

    pub fn write_schema(&mut self, schema: &Schema) -> fmt::Result {
        for declaration in schema.types() {
            write!(self.text, "{}", declaration.name)?;
            match &declaration.kind {
                TypeKind::Struct { fields, .. } => self.write_fields(fields)?,
                TypeKind::Union(variants) => {
                    for variant in variants {
                        write!(self.text, "|{}", variant.name)?;
                        if let Payload::Fields(fields) = &variant.payload {
                            self.write_fields(fields)?;
                        }
                    }
                }
                TypeKind::Enumeration(members) => {
                    for member in members {
                        write!(self.text, "|{}", member.name)?;
                    }
                }
            }

            writeln!(self.text)?;
        }

        Ok(())
    }

    pub fn write_fields(&mut self, fields: &[Field]) -> fmt::Result {
        write!(self.text, "{{")?;
        for field in fields {
            write!(self.text, "{}", field.name)?;
            write!(self.text, ",")?;
        }

        write!(self.text, "}}")
    }
}

impl Write for NameFingerprint {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.text.write_str(text)
    }
}
