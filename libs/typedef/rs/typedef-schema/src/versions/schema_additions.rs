use std::cell::LazyCell;
use std::collections::{HashMap, HashSet};

use crate::commit::{Entry, EntryKind, HistoryFileError};
use crate::model::{FieldId, MemberId, Payload, Schema, TypeKind, VariantId};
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
        let new_types: HashSet<_> = entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.kind,
                    EntryKind::STRUCT | EntryKind::UNION | EntryKind::ENUMERATION
                )
            })
            .map(|entry| entry.path.as_str())
            .collect();
        let new_variants: HashSet<_> = entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::VARIANT)
            .filter_map(|entry| entry.path.rsplit_once('.'))
            .collect();

        // A new type includes its children. Only additions to existing types
        // need individual IDs, so a complete initial model needs no index.
        let items = LazyCell::new(|| SchemaItemIndex::new(self.schema));

        for entry in entries {
            let reason = match entry.kind {
                EntryKind::FIELD => "a missing added field",
                EntryKind::VARIANT => "a missing added variant",
                EntryKind::MEMBER => "a missing added member",
                _ => continue,
            };
            let create_missing_item_error = || HistoryFileError::reject_entry(&entry.path, reason);
            let (parent, name) = entry
                .path
                .rsplit_once('.')
                .ok_or_else(create_missing_item_error)?;

            if new_types.contains(parent) {
                continue;
            }

            match entry.kind {
                EntryKind::FIELD => {
                    let parent = SchemaItemIndex::split_parent(parent);

                    if let (owner, Some(variant)) = parent
                        && (new_types.contains(owner) || new_variants.contains(&(owner, variant)))
                    {
                        continue;
                    }

                    let field = items
                        .fields
                        .get(&(parent, name))
                        .ok_or_else(create_missing_item_error)?;

                    additions.set_field(*field, minor);
                }
                EntryKind::VARIANT => {
                    let variant = items
                        .variants
                        .get(&(parent, name))
                        .ok_or_else(create_missing_item_error)?;

                    additions.set_variant(*variant, minor);
                }
                EntryKind::MEMBER => {
                    let member = items
                        .members
                        .get(&(parent, name))
                        .ok_or_else(create_missing_item_error)?;

                    additions.set_member(*member, minor);
                }
                _ => {}
            }
        }

        for declaration in self.schema.types() {
            if declaration.overlay.is_some() || new_types.contains(declaration.name.as_str()) {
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

                        if let Payload::Fields(fields) = &variant.payload
                            && !new_variants
                                .contains(&(declaration.name.as_str(), variant.name.as_str()))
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
}

/// The last separator in a field's parent can come from a union variant
/// (`Event.Added`) or a qualified struct name (`alias.Item`).
type FieldParent<'s> = (&'s str, Option<&'s str>);

/// Borrow the path components so lookup never has to format a path.
#[derive(Default)]
struct SchemaItemIndex<'s> {
    fields: HashMap<(FieldParent<'s>, &'s str), FieldId>,
    variants: HashMap<(&'s str, &'s str), VariantId>,
    members: HashMap<(&'s str, &'s str), MemberId>,
}

impl<'s> SchemaItemIndex<'s> {
    fn split_parent(parent: &str) -> FieldParent<'_> {
        match parent.rsplit_once('.') {
            Some((prefix, name)) => (prefix, Some(name)),
            None => (parent, None),
        }
    }

    fn new(schema: &'s Schema) -> Self {
        let mut items = Self::default();

        for declaration in schema.types() {
            let owner = declaration.name.as_str();

            match &declaration.kind {
                TypeKind::Struct { fields, .. } => {
                    let parent = Self::split_parent(owner);

                    for field in fields {
                        items
                            .fields
                            .entry((parent, &field.name))
                            .or_insert(field.id);
                    }
                }
                TypeKind::Union(variants) => {
                    for variant in variants {
                        let name = variant.name.as_str();

                        items.variants.entry((owner, name)).or_insert(variant.id);
                        if let Payload::Fields(fields) = &variant.payload {
                            for field in fields {
                                items
                                    .fields
                                    .entry(((owner, Some(name)), &field.name))
                                    .or_insert(field.id);
                            }
                        }
                    }
                }
                TypeKind::Enumeration(members) => {
                    for member in members {
                        items
                            .members
                            .entry((owner, &member.name))
                            .or_insert(member.id);
                    }
                }
            }
        }

        items
    }
}
