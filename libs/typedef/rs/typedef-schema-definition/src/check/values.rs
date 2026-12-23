use std::collections::HashSet;

use super::{NameCase, SchemaCheck};
use crate::error::DefinitionError;
use crate::model::{Field, Literal, LiteralError, Schema, TypeKind, TypeRef, Value};

impl SchemaCheck<'_> {
    pub(super) fn verify_constants(&self) -> Result<(), DefinitionError> {
        let mut names = HashSet::new();

        for constant in &self.schema.constants {
            let name = &constant.name;

            if !NameCase::CapitalizedSnake.matches(name) {
                return Err(DefinitionError::new(
                    constant.span,
                    format!("the constant name `{name}` must be CAPITALIZED_SNAKE_CASE"),
                ));
            }

            if !names.insert(name.as_str()) {
                return Err(DefinitionError::new(
                    constant.span,
                    format!("the constant `{name}` is declared twice"),
                ));
            }

            if !Self::accepts_literals(self.schema, &constant.ty) {
                return Err(DefinitionError::new(
                    constant.span,
                    format!(
                        "the constant `{name}` has type {}, but constants must be booleans, characters, strings, numbers or enumeration members",
                        constant.ty.keyword()
                    ),
                ));
            }

            if matches!(&constant.value, Literal::Name(other) if self.schema.find_constant(other).is_some())
            {
                return Err(DefinitionError::new(
                    constant.span,
                    format!(
                        "the constant `{name}` must be a value, not a reference to another constant"
                    ),
                ));
            }

            self.schema
                .resolve_value(&constant.value, &constant.ty)
                .map_err(|error| {
                    DefinitionError::new(
                        constant.span,
                        format!("invalid value for the constant `{name}`: {error}"),
                    )
                })?;
        }

        Ok(())
    }

    pub(super) fn verify_default(&self, field: &Field) -> Result<(), DefinitionError> {
        let Some(default) = &field.default else {
            return Ok(());
        };
        let name = &field.name;

        if field.optional || field.flatten {
            return Err(DefinitionError::new(
                field.span,
                format!("the field `{name}` has a default, so it can't be optional or flattened"),
            ));
        }

        if *default != Literal::Null && !Self::accepts_default(self.schema, field.ty.non_null()) {
            return Err(DefinitionError::new(
                field.span,
                format!(
                    "the field `{name}` has type {}, so its only allowed default is `null`; defaults are booleans, characters, strings, numbers, enumeration members, lists and records of them, and `{{}}` for a struct's defaults",
                    field.ty.keyword()
                ),
            ));
        }

        let value = self
            .schema
            .resolve_value(default, &field.ty)
            .map_err(|error| {
                DefinitionError::new(field.span, format!("invalid default for `{name}`: {error}"))
            })?;

        match (value, self.schema.resolve_struct(field.ty.non_null())) {
            (Value::Struct(_), Some(declaration)) => Err(DefinitionError::new(
                field.span,
                format!(
                    "invalid default for `{name}`: {}",
                    LiteralError::StructEntries {
                        name: declaration.name.clone()
                    }
                ),
            )),
            _ => Ok(()),
        }
    }

    fn accepts_default(schema: &Schema, ty: &TypeRef) -> bool {
        match ty {
            TypeRef::Declaration(_) if schema.resolve_struct(ty).is_some() => true,
            TypeRef::List(item, _) => Self::accepts_default(schema, item.non_null()),
            TypeRef::Record { value, .. } => Self::accepts_default(schema, value.non_null()),
            ty => Self::accepts_literals(schema, ty),
        }
    }

    pub(super) fn accepts_literals(schema: &Schema, ty: &TypeRef) -> bool {
        match ty {
            TypeRef::Bool | TypeRef::Char | TypeRef::String(..) | TypeRef::Number(..) => true,
            TypeRef::Declaration(name) => matches!(
                schema
                    .find_declaration(name)
                    .map(|declaration| &declaration.kind),
                Some(TypeKind::Enumeration(_))
            ),
            TypeRef::Bytes(_)
            | TypeRef::List(..)
            | TypeRef::Record { .. }
            | TypeRef::Nullable(_) => false,
        }
    }
}
