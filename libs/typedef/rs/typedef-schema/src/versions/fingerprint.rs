use std::collections::HashMap;
use std::fmt::{self, Write};

use super::AdditionTable;
use crate::CURRENT_ENCODING_REVISION;
use crate::model::{
    Field, Length, NumberKind, Payload, Range, Schema, TypeDeclaration, TypeKind, TypeRef,
};

const FNV_OFFSET: u32 = 0x811c_9dc5;
const FNV_PRIME: u32 = 0x0100_0193;

/// FNV-1a hash of type shapes and introduction minors; names, docs, tags and declaration order don't affect it.
pub struct TypeFingerprint<'d> {
    schema: &'d Schema,
    additions: &'d AdditionTable,
    text: String,
    type_indices: HashMap<&'d str, usize>,
}

impl<'d> TypeFingerprint<'d> {
    #[must_use]
    pub fn new(schema: &'d Schema, additions: &'d AdditionTable) -> Self {
        Self::at_revision(schema, additions, CURRENT_ENCODING_REVISION)
    }

    #[must_use]
    pub fn at_revision(
        schema: &'d Schema,
        additions: &'d AdditionTable,
        encoding_revision: u32,
    ) -> Self {
        let mut text = String::new();
        let _ = write!(text, "rev={encoding_revision};");

        Self {
            schema,
            additions,
            text,
            type_indices: HashMap::new(),
        }
    }

    #[must_use]
    pub fn hash_schema(schema: &'d Schema, additions: &'d AdditionTable) -> u32 {
        Self::hash_schema_at_revision(schema, additions, CURRENT_ENCODING_REVISION)
    }

    #[must_use]
    pub fn hash_schema_at_revision(
        schema: &'d Schema,
        additions: &'d AdditionTable,
        encoding_revision: u32,
    ) -> u32 {
        let mut fingerprint = Self::at_revision(schema, additions, encoding_revision);
        let mut types: Vec<&TypeDeclaration> = schema.types().iter().collect();

        types.sort_by(|a, b| a.name.cmp(&b.name));
        for declaration in types {
            let _ = write!(fingerprint, "{}=", declaration.name);
            let _ = fingerprint.write_declared_type(&declaration.name);
            let _ = writeln!(fingerprint);
        }

        fingerprint.into_hash()
    }

    #[must_use]
    pub fn hash_type(schema: &'d Schema, additions: &'d AdditionTable, name: &'d str) -> u32 {
        let mut fingerprint = Self::new(schema, additions);
        let _ = fingerprint.write_declared_type(name);

        fingerprint.into_hash()
    }

    #[must_use]
    pub fn into_hash(self) -> u32 {
        Self::hash_fnv1a(self.text.as_bytes())
    }

    #[must_use]
    pub fn hash_fnv1a(bytes: &[u8]) -> u32 {
        bytes.iter().fold(FNV_OFFSET, |hash, byte| {
            (hash ^ u32::from(*byte)).wrapping_mul(FNV_PRIME)
        })
    }

    pub fn write_declared_type(&mut self, name: &'d str) -> fmt::Result {
        if let Some(index) = self.type_indices.get(name) {
            return write!(self.text, "#{index}");
        }

        let index = self.type_indices.len();

        self.type_indices.insert(name, index);
        write!(self.text, "#{index}=")?;

        let Some(declaration) = self.schema.find_declaration(name) else {
            return write!(self.text, "?");
        };

        match &declaration.kind {
            TypeKind::Struct { parent, fields } => {
                write!(self.text, "struct")?;
                if let Some(parent) = parent {
                    write!(self.text, " extends ")?;
                    self.write_declared_type(parent)?;
                }

                self.write_fields(fields)
            }
            TypeKind::Union(variants) => {
                write!(self.text, "union{{")?;
                for variant in variants {
                    write!(
                        self.text,
                        "@{}",
                        self.additions.resolve_variant_minor(variant)
                    )?;
                    match &variant.payload {
                        Payload::Unit => {}
                        Payload::Value(ty) => {
                            write!(self.text, "(")?;
                            self.write_type(ty)?;
                            write!(self.text, ")")?;
                        }
                        Payload::Fields(fields) => self.write_fields(fields)?,
                    }

                    write!(self.text, ",")?;
                }

                write!(self.text, "}}")
            }
            TypeKind::Enumeration(members) => {
                write!(self.text, "enum{{")?;
                for (index, member) in (0..).zip(members) {
                    let value = member.value.unwrap_or(index);

                    write!(
                        self.text,
                        "@{}={value},",
                        self.additions.resolve_member_minor(member)
                    )?;
                }

                write!(self.text, "}}")
            }
        }
    }

    pub fn write_fields(&mut self, fields: &'d [Field]) -> fmt::Result {
        write!(self.text, "{{")?;
        for field in fields {
            write!(self.text, "@{}", self.additions.resolve_field_minor(field))?;
            if field.flatten {
                write!(self.text, "flatten ")?;
            }

            if field.optional {
                write!(self.text, "?")?;
            }

            write!(self.text, ":")?;
            self.write_type(&field.ty)?;
            if let Some(default) = self.schema.resolve_default(field) {
                write!(self.text, "={}", default.to_canonical())?;
            }

            write!(self.text, ",")?;
        }

        write!(self.text, "}}")
    }

    pub fn write_type(&mut self, ty: &'d TypeRef) -> fmt::Result {
        match ty {
            TypeRef::Bool => write!(self.text, "bool"),
            TypeRef::Char => write!(self.text, "char"),
            TypeRef::String(encoding, requirements) => {
                self.text.write_str(encoding.type_name())?;

                self.write_length(requirements.length)
            }
            TypeRef::Bytes(length) => {
                write!(self.text, "bytes")?;

                self.write_length(*length)
            }
            TypeRef::Number(kind, bounds) => {
                write!(self.text, "{}", kind.keyword())?;

                self.write_bounds(*kind, bounds)
            }
            TypeRef::List(item, length) => {
                write!(self.text, "list<")?;
                self.write_type(item)?;
                write!(self.text, ">")?;

                self.write_length(*length)
            }
            TypeRef::Record { key, value, length } => {
                write!(self.text, "record<")?;
                if !matches!(**key, TypeRef::String(crate::StringEncoding::Utf8, _)) {
                    self.write_type(key)?;
                    write!(self.text, ",")?;
                }

                self.write_type(value)?;
                write!(self.text, ">")?;

                self.write_length(*length)
            }
            TypeRef::Nullable(inner) => {
                self.write_type(inner)?;

                write!(self.text, "?")
            }
            TypeRef::Declaration(name) => self.write_declared_type(name),
        }
    }

    fn write_length(&mut self, length: Length) -> fmt::Result {
        if length.is_any() {
            return Ok(());
        }

        write!(self.text, "({length})")
    }

    fn write_bounds(&mut self, kind: NumberKind, bounds: &Range) -> fmt::Result {
        if bounds.is_any() {
            return Ok(());
        }

        let (min, max) = Schema::resolve_bounds(kind, bounds).unwrap_or((None, None));

        write!(self.text, "(")?;
        if let Some(min) = min {
            self.text.write_str(&min.to_canonical())?;
        }

        match max {
            Some(max) => write!(self.text, "..={})", max.to_canonical()),
            None => write!(self.text, "..)"),
        }
    }
}

impl Write for TypeFingerprint<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.text.write_str(text)
    }
}
