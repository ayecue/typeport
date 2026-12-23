use super::SchemaCheck;
use crate::error::DefinitionError;
use crate::model::{Length, Schema, Span, TypeRef};
use crate::pattern::PatternTable;

impl SchemaCheck<'_> {
    pub(super) fn verify_requirements(ty: &TypeRef, span: Span) -> Result<(), DefinitionError> {
        match ty {
            TypeRef::String(_, requirements) => {
                Self::verify_length(requirements.length, span)?;

                match &requirements.pattern {
                    Some(pattern) => PatternTable::compile(pattern).map(drop).map_err(|error| {
                        DefinitionError::new(span, format!("invalid pattern `{pattern}`: {error}"))
                    }),
                    None => Ok(()),
                }
            }
            TypeRef::Bytes(length) | TypeRef::List(_, length) | TypeRef::Record { length, .. } => {
                Self::verify_length(*length, span)
            }
            TypeRef::Number(kind, bounds) => Schema::resolve_bounds(*kind, bounds)
                .map(drop)
                .map_err(|error| {
                    DefinitionError::new(
                        span,
                        format!("invalid bounds for {}: {error}", kind.keyword()),
                    )
                }),
            TypeRef::Bool | TypeRef::Char | TypeRef::Nullable(_) | TypeRef::Declaration(_) => {
                Ok(())
            }
        }
    }

    pub fn verify_length(length: Length, span: Span) -> Result<(), DefinitionError> {
        if length.max.is_some_and(|max| max < length.min) {
            return Err(DefinitionError::new(
                span,
                format!("the length `{length}` has a minimum greater than its maximum"),
            ));
        }

        Ok(())
    }
}
