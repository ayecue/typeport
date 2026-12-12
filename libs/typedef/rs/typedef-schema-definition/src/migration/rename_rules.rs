use std::collections::HashSet;

use super::{Rename, Rule, VersionMigration};
use crate::EntryKind;
use crate::model::{Field, Payload, Renamable, Schema, TypeKind};

impl VersionMigration {
    pub fn apply_renames(&self, schema: &mut Schema) -> Result<(), String> {
        let mut previous_names = HashSet::new();

        for rename in &self.renames {
            let parent = rename.path.rsplit_once('.').map(|(parent, _)| parent);

            if !previous_names.insert((rename.kind, parent, rename.previous_name.as_str())) {
                return Err(format!(
                    "two items are renames of `{}`; an item converts to at most one item",
                    rename.previous_name
                ));
            }

            schema.set_previous_name(rename)?;
        }

        Ok(())
    }

    /// Gives the fields a minor adds the fills of its `up` rules.
    pub fn apply_fills(&self, schema: &mut Schema) -> Result<(), String> {
        for rule in &self.up.rules {
            let Rule::Fill { path, source } = rule else {
                continue;
            };

            schema
                .find_field_mut(path)
                .ok_or_else(|| format!("the filled field `{path}` doesn't exist"))?
                .fill = Some(source.clone());
        }

        Ok(())
    }
}

impl Schema {
    /// `Type.field` or `Union.Variant.field`.
    pub fn find_field_mut(&mut self, path: &str) -> Option<&mut Field> {
        let path: Vec<&str> = path.split('.').collect();
        let declaration = self
            .types
            .iter_mut()
            .find(|declaration| declaration.name == path[0])?;

        let fields = match (&mut declaration.kind, &path[1..]) {
            (TypeKind::Struct { fields, .. }, [_]) => fields,
            (TypeKind::Union(variants), [variant, _]) => {
                match &mut variants
                    .iter_mut()
                    .find(|item| item.name == *variant)?
                    .payload
                {
                    Payload::Fields(fields) => fields,
                    _ => return None,
                }
            }
            _ => return None,
        };
        let name = path.last()?;

        fields.iter_mut().find(|field| field.name == *name)
    }

    pub fn set_previous_name(&mut self, rename: &Rename) -> Result<(), String> {
        let path: Vec<&str> = rename.path.split('.').collect();
        let previous_name = rename.previous_name.clone();
        let absence_error = || format!("the renamed item `{}` doesn't exist", rename.path);

        if matches!(
            rename.kind,
            EntryKind::STRUCT | EntryKind::UNION | EntryKind::ENUMERATION
        ) && path.len() == 1
        {
            let names: Vec<&str> = self.types.iter().map(|item| item.name.as_str()).collect();

            Self::verify_previous_name(rename, &names)?;

            self.types
                .iter_mut()
                .find(|declaration| declaration.name == path[0])
                .ok_or_else(absence_error)?
                .previous_name = Some(previous_name);

            return Ok(());
        }

        let declaration = self
            .types
            .iter_mut()
            .find(|declaration| declaration.name == path[0]);

        match (rename.kind, declaration, &path[1..]) {
            (EntryKind::FIELD, Some(declaration), [field]) => {
                let TypeKind::Struct { fields, .. } = &mut declaration.kind else {
                    return Err(absence_error());
                };

                Self::set_field_previous_name(rename, fields, field)?;
            }
            (EntryKind::FIELD, Some(declaration), [variant, field]) => {
                let TypeKind::Union(variants) = &mut declaration.kind else {
                    return Err(absence_error());
                };
                let Some(Payload::Fields(fields)) = variants
                    .iter_mut()
                    .find(|item| item.name == *variant)
                    .map(|variant| &mut variant.payload)
                else {
                    return Err(absence_error());
                };

                Self::set_field_previous_name(rename, fields, field)?;
            }
            (EntryKind::VARIANT, Some(declaration), [variant]) => {
                let TypeKind::Union(variants) = &mut declaration.kind else {
                    return Err(absence_error());
                };

                Self::verify_previous_name(rename, &Self::collect_names(variants))?;
                variants
                    .iter_mut()
                    .find(|item| item.name == *variant)
                    .ok_or_else(absence_error)?
                    .previous_name = Some(previous_name);
            }
            (EntryKind::MEMBER, Some(declaration), [member]) => {
                let TypeKind::Enumeration(members) = &mut declaration.kind else {
                    return Err(absence_error());
                };

                Self::verify_previous_name(rename, &Self::collect_names(members))?;
                members
                    .iter_mut()
                    .find(|item| item.name == *member)
                    .ok_or_else(absence_error)?
                    .previous_name = Some(previous_name);
            }
            _ => return Err(absence_error()),
        }

        Ok(())
    }

    pub fn set_field_previous_name(
        rename: &Rename,
        fields: &mut [Field],
        name: &str,
    ) -> Result<(), String> {
        Self::verify_previous_name(rename, &Self::collect_names(fields))?;

        fields
            .iter_mut()
            .find(|field| field.name == name)
            .ok_or_else(|| format!("the renamed item `{}` doesn't exist", rename.path))?
            .previous_name = Some(rename.previous_name.clone());

        Ok(())
    }

    /// A sibling with the previous name would also pair with the previous item.
    pub fn verify_previous_name(rename: &Rename, names: &[&str]) -> Result<(), String> {
        if names.contains(&rename.previous_name.as_str()) {
            return Err(format!(
                "`{}` is a rename of `{}`, but an item of that name still exists",
                rename.path, rename.previous_name
            ));
        }

        Ok(())
    }

    fn collect_names<T: Renamable>(items: &[T]) -> Vec<&str> {
        items.iter().map(Renamable::name).collect()
    }
}
