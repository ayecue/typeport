use std::collections::HashSet;

use super::{NameCase, SchemaCheck};
use crate::error::DefinitionError;
use crate::model::{Field, TypeDeclaration, TypeKind, TypeRef};

impl<'a> SchemaCheck<'a> {
    pub fn verify_fields(&self, fields: &[Field]) -> Result<(), DefinitionError> {
        let mut names = HashSet::new();

        self.verify_field_list(fields, &mut names, &mut Vec::new())
    }

    pub(super) fn verify_struct_fields(
        &self,
        declaration: &'a TypeDeclaration,
    ) -> Result<(), DefinitionError> {
        self.verify_struct_field_list(declaration, &mut HashSet::new(), &mut Vec::new())?;

        Self::verify_json_keys(declaration, &self.schema.resolve_struct_fields(declaration))
    }

    fn verify_json_keys(
        declaration: &TypeDeclaration,
        fields: &[&Field],
    ) -> Result<(), DefinitionError> {
        let mut keys = HashSet::new();

        for field in fields.iter().filter(|field| !field.flatten) {
            let key = field.to_json_key();

            if !keys.insert(key.clone()) {
                return Err(DefinitionError::new(
                    field.span,
                    format!(
                        "two fields of `{}` have the JSON key `{key}`; give one another `@json_name`",
                        declaration.name
                    ),
                ));
            }
        }

        Ok(())
    }

    fn verify_struct_field_list(
        &self,
        declaration: &'a TypeDeclaration,
        names: &mut HashSet<&'a str>,
        flatten_path: &mut Vec<&'a str>,
    ) -> Result<(), DefinitionError> {
        let TypeKind::Struct { parent, fields } = &declaration.kind else {
            return Ok(());
        };

        if let Some(parent) = parent.as_deref().and_then(|parent| self.types.get(parent)) {
            self.verify_struct_field_list(parent, names, flatten_path)?;
        }

        self.verify_field_list(fields, names, flatten_path)
    }

    pub(super) fn verify_field_list(
        &self,
        fields: &'a [Field],
        names: &mut HashSet<&'a str>,
        flatten_path: &mut Vec<&'a str>,
    ) -> Result<(), DefinitionError> {
        for field in fields {
            if !NameCase::Snake.matches(&field.name) {
                return Err(DefinitionError::new(
                    field.span,
                    format!("the field name `{}` must be snake_case", field.name),
                ));
            }

            self.verify_type(&field.ty, field.span)?;
            self.verify_default(field)?;
            if !field.flatten {
                if !names.insert(&field.name) {
                    return Err(DefinitionError::new(
                        field.span,
                        format!("the field `{}` is declared twice", field.name),
                    ));
                }

                continue;
            }

            let flatten_target = match &field.ty {
                TypeRef::Declaration(name) if !field.optional => self.types.get(name.as_str()),
                _ => None,
            };
            let Some(
                target @ TypeDeclaration {
                    name,
                    kind: TypeKind::Struct { .. },
                    ..
                },
            ) = flatten_target
            else {
                return Err(DefinitionError::new(
                    field.span,
                    format!(
                        "the flattened field `{}` must be a struct type, and can't be optional or nullable",
                        field.name
                    ),
                ));
            };

            if flatten_path.contains(&name.as_str()) {
                return Err(DefinitionError::new(
                    field.span,
                    format!(
                        "the struct `{name}` flattens itself, directly or through another struct"
                    ),
                ));
            }

            flatten_path.push(name);
            self.verify_struct_field_list(target, names, flatten_path)?;
            flatten_path.pop();
        }

        Ok(())
    }
}
