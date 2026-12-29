use std::collections::{HashMap, HashSet};

use super::SchemaCheck;
use crate::error::DefinitionError;
use crate::model::{Member, Payload, TypeDeclaration, TypeKind};

pub const MAX_UNION_VARIANTS: usize = 256;

impl SchemaCheck<'_> {
    pub(super) fn verify_declaration(
        &self,
        declaration: &TypeDeclaration,
    ) -> Result<(), DefinitionError> {
        match &declaration.kind {
            TypeKind::Struct { .. } => self.verify_struct_fields(declaration),
            TypeKind::Union(variants) => {
                if variants.is_empty() {
                    return Err(DefinitionError::new(
                        declaration.span,
                        format!(
                            "the union `{}` requires at least one variant",
                            declaration.name
                        ),
                    ));
                }

                if variants.len() > MAX_UNION_VARIANTS {
                    return Err(DefinitionError::new(
                        declaration.span,
                        format!(
                            "the union `{}` has {} variants, but at most {MAX_UNION_VARIANTS} are supported",
                            declaration.name,
                            variants.len()
                        ),
                    ));
                }

                let mut names = HashSet::new();

                for variant in variants {
                    Self::verify_member_name(&mut names, &variant.name, variant.span)?;

                    match &variant.payload {
                        Payload::Unit => {}
                        Payload::Value(ty) => self.verify_type(ty, variant.span)?,
                        Payload::Fields(fields) => self.verify_fields(fields)?,
                    }
                }

                Ok(())
            }
            TypeKind::Enumeration(members) => {
                if members.is_empty() {
                    return Err(DefinitionError::new(
                        declaration.span,
                        format!(
                            "the enumeration `{}` requires at least one member",
                            declaration.name
                        ),
                    ));
                }

                Self::verify_member_values(declaration, members)?;

                let mut names = HashSet::new();

                for member in members {
                    Self::verify_member_name(&mut names, &member.name, member.span)?;
                }

                Ok(())
            }
        }
    }

    pub(super) fn verify_parent(
        &self,
        declaration: &TypeDeclaration,
    ) -> Result<(), DefinitionError> {
        let mut path = vec![declaration.name.as_str()];
        let mut current = declaration;

        while let TypeKind::Struct {
            parent: Some(parent),
            ..
        } = &current.kind
        {
            let Some(next) = self.types.get(parent.as_str()) else {
                return Err(DefinitionError::new(
                    current.span,
                    format!("no type `{parent}` is declared"),
                ));
            };

            if !matches!(next.kind, TypeKind::Struct { .. }) {
                return Err(DefinitionError::new(
                    current.span,
                    format!(
                        "the struct `{}` extends `{parent}`, which isn't a struct",
                        current.name
                    ),
                ));
            }

            if path.contains(&parent.as_str()) {
                return Err(DefinitionError::new(
                    declaration.span,
                    format!(
                        "the struct `{}` extends itself, directly or through another struct",
                        declaration.name
                    ),
                ));
            }

            path.push(parent);
            current = next;
        }

        Ok(())
    }

    pub(super) fn verify_member_values(
        declaration: &TypeDeclaration,
        members: &[Member],
    ) -> Result<(), DefinitionError> {
        if members.iter().any(|member| member.value.is_some())
            && let Some(member) = members.iter().find(|member| member.value.is_none())
        {
            return Err(DefinitionError::new(
                member.span,
                format!(
                    "the enumeration `{}` assigns values to only some members; assign every member a value, or none",
                    declaration.name
                ),
            ));
        }

        let mut values = HashMap::new();

        for member in members {
            if let Some(value) = member.value
                && let Some(other) = values.insert(value, &member.name)
            {
                return Err(DefinitionError::new(
                    member.span,
                    format!("the value {value} is already used by the member `{other}`"),
                ));
            }
        }

        Ok(())
    }
}
