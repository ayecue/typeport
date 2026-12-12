use typedef_schema_definition::{Payload, Schema, TagList, TypeKind};

use super::{
    Entry, EntryKind, HistoryError, MajorFooter, OrdinaryTagDeclaration, SchemaEntryWriter,
};

pub trait HistoryDefinition: Clone {
    /// Only the items the definition declares itself.
    fn to_entries(&self) -> Vec<Entry>;

    fn to_footer(&self) -> MajorFooter;

    fn complete_footer(
        &self,
        _footer: &mut MajorFooter,
        _versions: &[typedef_schema_definition::Version],
    ) {
    }

    fn show_footer_extension(extension: &[u8]) -> Result<Vec<String>, HistoryError> {
        if extension.is_empty() {
            return Ok(Vec::new());
        }

        Ok(vec![format!("{} opaque bytes", extension.len())])
    }

    fn normalize_entries(entries: &mut [Entry]) {
        SchemaEntryWriter::normalize_entries(entries);
    }

    fn normalize_patch_entries(entries: &mut [Entry], full: &[Entry]) {
        SchemaEntryWriter::normalize_patch_entries(entries, full);
    }

    /// A patch replaces a setting of the same kind and path, and changing one makes a minor; imports are settings.
    fn is_setting(kind: EntryKind) -> bool {
        kind == EntryKind::IMPORT
    }

    fn describe_kind(kind: EntryKind) -> &'static str {
        match kind {
            EntryKind::STRUCT => "struct",
            EntryKind::UNION => "union",
            EntryKind::ENUMERATION => "enum",
            EntryKind::FIELD => "field",
            EntryKind::VARIANT => "variant",
            EntryKind::MEMBER => "member",
            EntryKind::CONSTANT => "const",
            EntryKind::IMPORT => "import",
            EntryKind::TAG_DECLARATION => "tag",
            EntryKind::TAG_VALUE => "tag value",
            _ => "entry",
        }
    }
}

impl HistoryDefinition for Schema {
    fn to_entries(&self) -> Vec<Entry> {
        SchemaEntryWriter::new(self).into_entries()
    }

    fn to_footer(&self) -> MajorFooter {
        let mut footer = MajorFooter::default();

        for declaration in self.tags() {
            if declaration.is_const || declaration.origin.is_some() {
                continue;
            }

            footer
                .ordinary_tag_declarations
                .push(OrdinaryTagDeclaration {
                    docs: declaration.docs.lines().to_vec(),
                    name: declaration.name.clone(),
                    ty: declaration.ty.clone(),
                    places: declaration
                        .places
                        .iter()
                        .map(|place| {
                            typedef_schema_definition::TagPlace::keyword(*place).to_owned()
                        })
                        .collect(),
                    repeatable: declaration.repeatable,
                });
        }

        for constant in self.constants() {
            if constant.origin.is_none() {
                footer.push_item(self, &constant.name, &constant.docs, &TagList::default());
            }
        }

        for declaration in self.types() {
            if declaration.origin.is_some() || declaration.overlay.is_some() {
                continue;
            }

            footer.push_item(
                self,
                &declaration.name,
                &declaration.docs,
                &declaration.tags,
            );

            match &declaration.kind {
                TypeKind::Struct { fields, .. } => {
                    for field in fields {
                        let path = format!("{}.{}", declaration.name, field.name);

                        footer.push_item(self, &path, &field.docs, &field.tags);
                    }
                }
                TypeKind::Union(variants) => {
                    for variant in variants {
                        let path = format!("{}.{}", declaration.name, variant.name);

                        footer.push_item(self, &path, &variant.docs, &variant.tags);
                        if let Payload::Fields(fields) = &variant.payload {
                            for field in fields {
                                let path = format!("{path}.{}", field.name);

                                footer.push_item(self, &path, &field.docs, &field.tags);
                            }
                        }
                    }
                }
                TypeKind::Enumeration(members) => {
                    for member in members {
                        let path = format!("{}.{}", declaration.name, member.name);

                        footer.push_item(self, &path, &member.docs, &member.tags);
                    }
                }
            }
        }

        footer
    }
}
