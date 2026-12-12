use super::SchemaCheck;
use crate::error::DefinitionError;
use crate::model::{Payload, TypeDeclaration, TypeKind, TypeRef};

impl<'a> SchemaCheck<'a> {
    /// A `list` or `record` may contain its own type.
    pub(super) fn verify_self_containment(
        &self,
        declaration: &'a TypeDeclaration,
        path: &mut Vec<&'a str>,
    ) -> Result<(), DefinitionError> {
        if path.contains(&declaration.name.as_str()) {
            return Err(DefinitionError::new(
                declaration.span,
                format!(
                    "the type `{}` contains itself; wrap the reference in a `list` or `record`",
                    declaration.name
                ),
            ));
        }

        path.push(&declaration.name);

        let fields: Vec<&TypeRef> = match &declaration.kind {
            TypeKind::Struct { .. } => self
                .schema
                .resolve_struct_fields(declaration)
                .into_iter()
                .map(|field| &field.ty)
                .collect(),
            TypeKind::Union(variants) => variants
                .iter()
                .flat_map(|variant| match &variant.payload {
                    Payload::Unit => Vec::new(),
                    Payload::Value(ty) => vec![ty],
                    Payload::Fields(fields) => fields.iter().map(|field| &field.ty).collect(),
                })
                .collect(),
            TypeKind::Enumeration(_) => Vec::new(),
        };

        for ty in fields {
            if let TypeRef::Declaration(name) = ty.non_null()
                && let Some(inner) = self.types.get(name.as_str())
            {
                self.verify_self_containment(inner, path)?;
            }
        }

        path.pop();

        Ok(())
    }
}
