use super::SchemaCheck;
use crate::error::DefinitionError;
use crate::model::{Field, OVERLAY_SUFFIX, OVERLAY_TAG, TypeDeclaration};

impl SchemaCheck<'_> {
    pub(super) fn verify_overlays(&self) -> Result<(), DefinitionError> {
        for field in self
            .schema
            .list_fields()
            .filter(|field| field.tags.has(OVERLAY_TAG))
        {
            if self.schema.resolve_struct(&field.ty).is_none() {
                return Err(DefinitionError::new(
                    field.span,
                    format!(
                        "the field `{}` is tagged `{OVERLAY_TAG}`, so its type must be a struct, nullable or not",
                        field.name
                    ),
                ));
            }
        }

        for declaration in self.schema.resolve_overlay_targets() {
            let overlay = format!("{}{OVERLAY_SUFFIX}", declaration.name);

            if let Some(other) = self.types.get(overlay.as_str()) {
                return Err(DefinitionError::new(
                    other.span,
                    format!(
                        "`{overlay}` is declared, but `@{OVERLAY_TAG}` declares the overlay of `{}` by that name",
                        declaration.name
                    ),
                ));
            }

            for field in self.schema.resolve_struct_fields(declaration) {
                self.verify_overlaid_field(declaration, field)?;
            }
        }

        Ok(())
    }

    fn verify_overlaid_field(
        &self,
        declaration: &TypeDeclaration,
        field: &Field,
    ) -> Result<(), DefinitionError> {
        let Some(inner) = self.schema.resolve_struct(&field.ty) else {
            return Ok(());
        };
        let (name, owner) = (&field.name, &declaration.name);

        match (field.optional, field.ty.is_nullable()) {
            (true, true) => Err(DefinitionError::new(
                field.span,
                format!(
                    "the field `{name}` of `{owner}` is optional and nullable, which its overlay cannot distinguish; make it either optional or nullable"
                ),
            )),
            (false, false) => Ok(()),
            _ if self.is_default_constructible(inner) => Ok(()),
            _ => Err(DefinitionError::new(
                field.span,
                format!(
                    "the field `{name}` of `{owner}` is optional or nullable, so its overlay builds a `{}` from defaults; give every field of `{}` a default or make it optional",
                    inner.name, inner.name
                ),
            )),
        }
    }

    fn is_default_constructible(&self, declaration: &TypeDeclaration) -> bool {
        self.schema
            .resolve_struct_properties(declaration)
            .iter()
            .all(|field| field.optional || field.default.is_some())
    }
}
