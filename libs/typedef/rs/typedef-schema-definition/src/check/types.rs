use super::SchemaCheck;
use crate::error::DefinitionError;
use crate::model::{Span, TypeKind, TypeRef};

impl SchemaCheck<'_> {
    pub fn verify_type(&self, ty: &TypeRef, span: Span) -> Result<(), DefinitionError> {
        Self::verify_requirements(ty, span)?;

        match ty {
            TypeRef::Bool
            | TypeRef::Char
            | TypeRef::String(..)
            | TypeRef::Bytes(_)
            | TypeRef::Number(..) => Ok(()),
            TypeRef::List(item, _) => self.verify_type(item, span),
            TypeRef::Record { key, value, .. } => {
                self.verify_record_key(key, span)?;

                self.verify_type(value, span)
            }
            TypeRef::Nullable(inner) => self.verify_type(inner, span),
            TypeRef::Declaration(name) if self.types.contains_key(name.as_str()) => Ok(()),
            TypeRef::Declaration(name) => Err(DefinitionError::new(
                span,
                format!("no type `{name}` is declared"),
            )),
        }
    }

    fn verify_record_key(&self, key: &TypeRef, span: Span) -> Result<(), DefinitionError> {
        let is_enumeration = |name: &str| {
            matches!(
                self.types.get(name).map(|declaration| &declaration.kind),
                Some(TypeKind::Enumeration(_))
            )
        };

        match key {
            TypeRef::String(..) => self.verify_type(key, span),
            TypeRef::Declaration(name) if is_enumeration(name) => Ok(()),
            TypeRef::Declaration(name) if !self.types.contains_key(name.as_str()) => {
                self.verify_type(key, span)
            }
            _ => Err(DefinitionError::new(
                span,
                format!(
                    "the keys of a record must be `string` or an enumeration, not {}",
                    key.keyword()
                ),
            )),
        }
    }
}
