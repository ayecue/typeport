use crate::commit::{Entry, EntryKind, HistoryFileError};
use crate::model::{Field, Member, Payload, Schema, TypeKind, Variant};
use crate::versions::AdditionTable;

pub struct SchemaAdditionRecorder<'s> {
    schema: &'s Schema,
}

impl<'s> SchemaAdditionRecorder<'s> {
    #[must_use]
    pub fn new(schema: &'s Schema) -> Self {
        Self { schema }
    }

    pub fn add_entries(
        &self,
        additions: &mut AdditionTable,
        entries: &[Entry],
        minor: u16,
    ) -> Result<(), HistoryFileError> {
        let new_types: Vec<_> = entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.kind,
                    EntryKind::STRUCT | EntryKind::UNION | EntryKind::ENUMERATION
                )
            })
            .map(|entry| entry.path.as_str())
            .collect();
        let new_variants: Vec<_> = entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::VARIANT)
            .map(|entry| entry.path.as_str())
            .collect();

        for entry in entries {
            match entry.kind {
                EntryKind::FIELD => {
                    if new_types.iter().chain(&new_variants).any(|parent| {
                        entry
                            .path
                            .strip_prefix(*parent)
                            .is_some_and(|suffix| suffix.starts_with('.'))
                    }) {
                        continue;
                    }

                    let field = self.find_field(&entry.path).ok_or_else(|| {
                        HistoryFileError::reject_entry(&entry.path, "a missing added field")
                    })?;

                    additions.set_field(field.id, minor);
                }
                EntryKind::VARIANT => {
                    if entry
                        .parent_path()
                        .is_some_and(|parent| new_types.contains(&parent))
                    {
                        continue;
                    }

                    let variant = self.find_variant(&entry.path).ok_or_else(|| {
                        HistoryFileError::reject_entry(&entry.path, "a missing added variant")
                    })?;

                    additions.set_variant(variant.id, minor);
                }
                EntryKind::MEMBER => {
                    if entry
                        .parent_path()
                        .is_some_and(|parent| new_types.contains(&parent))
                    {
                        continue;
                    }

                    let member = self.find_member(&entry.path).ok_or_else(|| {
                        HistoryFileError::reject_entry(&entry.path, "a missing added member")
                    })?;

                    additions.set_member(member.id, minor);
                }
                _ => {}
            }
        }

        for declaration in self.schema.types() {
            if declaration.overlay.is_some() || new_types.contains(&declaration.name.as_str()) {
                continue;
            }

            match &declaration.kind {
                TypeKind::Struct { fields, .. } => {
                    for field in fields {
                        let minor = additions.resolve_field_minor(field);

                        additions.set_field(field.id, minor);
                    }
                }
                TypeKind::Union(variants) => {
                    for variant in variants {
                        let minor = additions.resolve_variant_minor(variant);

                        additions.set_variant(variant.id, minor);

                        let variant_path = format!("{}.{}", declaration.name, variant.name);

                        if !new_variants.contains(&variant_path.as_str())
                            && let Payload::Fields(fields) = &variant.payload
                        {
                            for field in fields {
                                let minor = additions.resolve_field_minor(field);

                                additions.set_field(field.id, minor);
                            }
                        }
                    }
                }
                TypeKind::Enumeration(members) => {
                    for member in members {
                        let minor = additions.resolve_member_minor(member);

                        additions.set_member(member.id, minor);
                    }
                }
            }
        }

        Ok(())
    }

    pub fn add_imports(
        &self,
        previous: Option<&AdditionTable>,
        additions: &mut AdditionTable,
        minor: u16,
    ) {
        for (name, version) in self.schema.resolve_origins() {
            let previous_minors = previous
                .and_then(|additions| {
                    let minors = additions.find_import_minors(name);

                    (!minors.is_empty()).then_some(minors)
                })
                .unwrap_or(&[]);

            additions.set_import_minor(name, previous_minors, None, minor, version.minor);
        }
    }

    fn find_field(&self, path: &str) -> Option<&'s Field> {
        for declaration in self.schema.types() {
            match &declaration.kind {
                TypeKind::Struct { fields, .. } => {
                    for field in fields {
                        if format!("{}.{}", declaration.name, field.name) == path {
                            return Some(field);
                        }
                    }
                }
                TypeKind::Union(variants) => {
                    for variant in variants {
                        if let Payload::Fields(fields) = &variant.payload {
                            for field in fields {
                                if format!("{}.{}.{}", declaration.name, variant.name, field.name)
                                    == path
                                {
                                    return Some(field);
                                }
                            }
                        }
                    }
                }
                TypeKind::Enumeration(_) => {}
            }
        }

        None
    }

    fn find_variant(&self, path: &str) -> Option<&'s Variant> {
        self.schema.types().iter().find_map(|declaration| {
            let TypeKind::Union(variants) = &declaration.kind else {
                return None;
            };

            variants
                .iter()
                .find(|variant| format!("{}.{}", declaration.name, variant.name) == path)
        })
    }

    fn find_member(&self, path: &str) -> Option<&'s Member> {
        self.schema.types().iter().find_map(|declaration| {
            let TypeKind::Enumeration(members) = &declaration.kind else {
                return None;
            };

            members
                .iter()
                .find(|member| format!("{}.{}", declaration.name, member.name) == path)
        })
    }
}
