use typedef_schema::{DefinitionError, Span, TypeKind, TypeRef};

use super::ConstraintTable;

impl ConstraintTable<'_> {
    pub(super) fn verify_failure(&self, ty: &TypeRef, span: Span) -> Result<(), DefinitionError> {
        self.verify_declared_failure(ty, span, "a response's failure type")
    }

    pub(super) fn verify_declared_failure(
        &self,
        ty: &TypeRef,
        span: Span,
        description: &str,
    ) -> Result<(), DefinitionError> {
        self.schema.verify_type(ty, span)?;

        let declaration = match ty {
            TypeRef::Declaration(name) => self.definition.schema.find_declaration(name),
            _ => None,
        };

        match declaration.map(|declaration| &declaration.kind) {
            Some(TypeKind::Enumeration(_) | TypeKind::Union(_)) => Ok(()),
            _ => Err(DefinitionError::new(
                span,
                format!("{description} must be a declared enumeration or union"),
            )),
        }
    }
}
