use std::collections::HashMap;

use serde_json::{Value as Json, json};
use typedef_schema_definition::{
    Field, Literal, Member, OVERLAY_TAG, Payload, Schema, TYPEDEF_SCHEMA, TYPEDEF_VERSION, TagList,
    TagPlace, TypeKind, Variant,
};

use crate::{Entry, EntryKind, LiteralData, TypeCode};

const OPTIONAL: u8 = 1;
const FLATTEN: u8 = 2;
/// The fields follow as `Union.Variant.field` entries.
pub(crate) const FIELDS_PAYLOAD: u8 = 0;

/// Imported items, overlays generated from `@overlay`, docs and tags that aren't versioned have no entries.
pub struct SchemaEntryWriter<'s> {
    schema: &'s Schema,
    entries: Vec<Entry>,
}

impl<'s> SchemaEntryWriter<'s> {
    #[must_use]
    pub fn new(schema: &'s Schema) -> Self {
        Self {
            schema,
            entries: Vec::new(),
        }
    }

    #[must_use]
    pub fn into_entries(mut self) -> Vec<Entry> {
        self.write_imports();
        self.write_tag_declarations();
        self.write_constants();
        self.write_types();

        self.entries
    }

    #[must_use]
    pub fn to_literal_json(literal: &Literal) -> Json {
        LiteralData::encode(literal)
    }

    pub fn write_tags(schema: &Schema, entries: &mut Vec<Entry>, path: &str, tags: &TagList) {
        for tag in tags.tags() {
            let is_const = schema
                .find_tag_declaration(&tag.name)
                .is_some_and(|declaration| declaration.is_const);

            if !is_const {
                continue;
            }

            let value = tag.value.as_ref().map_or(Json::Null, Self::to_literal_json);

            entries.push(Entry::new(
                EntryKind::TAG_VALUE,
                path,
                vec![Json::from(tag.name.clone()), value],
            ));
        }
    }

    /// With the type the field declares, before `@overlay` changes it.
    #[must_use]
    pub fn create_field_entry(
        schema: &Schema,
        kind: EntryKind,
        parent: &str,
        field: &Field,
    ) -> Entry {
        let mut flags = 0;

        if field.optional {
            flags |= OPTIONAL;
        }

        if field.flatten {
            flags |= FLATTEN;
        }

        let ty = if field.tags.has(OVERLAY_TAG) {
            schema.resolve_overlay_target_type(&field.ty)
        } else {
            field.ty.clone()
        };

        Entry::new(
            kind,
            format!("{parent}.{}", field.name),
            vec![
                TypeCode::encode(&ty),
                Json::from(flags),
                field
                    .default
                    .as_ref()
                    .map_or(Json::Null, Self::to_literal_json),
                Json::from(field.order),
            ],
        )
    }

    #[must_use]
    pub fn read_field_flags(entry: &Entry) -> (bool, bool) {
        let flags = entry.attribute(1).as_u64().unwrap_or(0);

        (
            flags & u64::from(OPTIONAL) != 0,
            flags & u64::from(FLATTEN) != 0,
        )
    }

    fn write_imports(&mut self) {
        if self.schema.uses_typedef() {
            self.entries.push(Entry::new(
                EntryKind::IMPORT,
                TYPEDEF_SCHEMA,
                vec![
                    json!(TYPEDEF_VERSION.major),
                    json!(TYPEDEF_VERSION.minor),
                    Json::Null,
                ],
            ));
        }

        for import in self.schema.imports() {
            self.entries.push(Entry::new(
                EntryKind::IMPORT,
                import.name.clone(),
                vec![
                    json!(import.version.major),
                    json!(import.version.minor),
                    import.alias.clone().map_or(Json::Null, Json::from),
                ],
            ));
        }
    }

    fn write_tag_declarations(&mut self) {
        for declaration in self.schema.tags() {
            if !declaration.is_const || declaration.origin.is_some() {
                continue;
            }

            let places: Vec<Json> = declaration
                .places
                .iter()
                .map(|place| Json::from(TagPlace::keyword(*place)))
                .collect();

            self.entries.push(Entry::new(
                EntryKind::TAG_DECLARATION,
                declaration.name.clone(),
                vec![
                    declaration.ty.as_ref().map_or(Json::Null, TypeCode::encode),
                    Json::Array(places),
                    Json::from(u8::from(declaration.repeatable)),
                ],
            ));
        }
    }

    fn write_constants(&mut self) {
        for constant in self.schema.constants() {
            if constant.origin.is_some() {
                continue;
            }

            self.entries.push(Entry::new(
                EntryKind::CONSTANT,
                constant.name.clone(),
                vec![
                    TypeCode::encode(&constant.ty),
                    Self::to_literal_json(&constant.value),
                ],
            ));
        }
    }

    fn write_types(&mut self) {
        for declaration in self.schema.types() {
            if declaration.origin.is_some() || declaration.overlay.is_some() {
                continue;
            }

            let name = &declaration.name;

            match &declaration.kind {
                TypeKind::Struct { parent, fields } => {
                    self.entries.push(Entry::new(
                        EntryKind::STRUCT,
                        name.clone(),
                        vec![parent.clone().map_or(Json::Null, Json::from)],
                    ));
                    self.write_item_tags(name, &declaration.tags);
                    self.write_fields(name, fields);
                }
                TypeKind::Union(variants) => {
                    self.entries
                        .push(Entry::new(EntryKind::UNION, name.clone(), Vec::new()));
                    self.write_item_tags(name, &declaration.tags);
                    for variant in variants {
                        self.write_variant(name, variant);
                    }
                }
                TypeKind::Enumeration(members) => {
                    self.entries
                        .push(Entry::new(EntryKind::ENUMERATION, name.clone(), Vec::new()));
                    self.write_item_tags(name, &declaration.tags);
                    for (value, member) in Member::resolve_values(members) {
                        self.write_member(name, member, value);
                    }
                }
            }
        }
    }

    fn write_fields(&mut self, parent: &str, fields: &[Field]) {
        for field in fields {
            let entry = Self::create_field_entry(self.schema, EntryKind::FIELD, parent, field);
            let path = entry.path.clone();

            self.entries.push(entry);
            self.write_item_tags(&path, &field.tags);
        }
    }

    fn write_variant(&mut self, union: &str, variant: &Variant) {
        let path = format!("{union}.{}", variant.name);
        let payload = match &variant.payload {
            Payload::Unit => Json::Null,
            Payload::Value(ty) => TypeCode::encode(ty),
            Payload::Fields(_) => Json::from(FIELDS_PAYLOAD),
        };

        self.entries.push(Entry::new(
            EntryKind::VARIANT,
            path.clone(),
            vec![payload, Json::from(variant.index)],
        ));
        self.write_item_tags(&path, &variant.tags);
        if let Payload::Fields(fields) = &variant.payload {
            self.write_fields(&path, fields);
        }
    }

    fn write_member(&mut self, enumeration: &str, member: &Member, value: u32) {
        let path = format!("{enumeration}.{}", member.name);

        self.entries.push(Entry::new(
            EntryKind::MEMBER,
            path.clone(),
            vec![Json::from(value)],
        ));
        self.write_item_tags(&path, &member.tags);
    }

    pub fn normalize_entries(entries: &mut [Entry]) {
        let mut field_orders = HashMap::new();
        let mut variant_indices = HashMap::new();
        let mut member_positions = HashMap::new();

        for entry in entries {
            match entry.kind {
                EntryKind::FIELD => {
                    let order = field_orders
                        .entry(entry.parent_path().unwrap_or("").to_owned())
                        .or_insert(0);
                    let value = entry.attribute(3).as_u64().unwrap_or(*order);

                    Self::set_attribute(entry, 3, Json::from(value));
                    *order += 1;
                }
                EntryKind::VARIANT => {
                    let index = variant_indices
                        .entry(entry.parent_path().unwrap_or("").to_owned())
                        .or_insert(0);
                    let value = entry.attribute(1).as_u64().unwrap_or(*index);

                    Self::set_attribute(entry, 1, Json::from(value));
                    *index += 1;
                }
                EntryKind::MEMBER => {
                    let position = member_positions
                        .entry(entry.parent_path().unwrap_or("").to_owned())
                        .or_insert(0);
                    let value = entry.attribute(0).as_u64().unwrap_or(*position);

                    Self::set_attribute(entry, 0, Json::from(value));
                    *position += 1;
                }
                _ => {}
            }
        }
    }

    pub fn normalize_patch_entries(entries: &mut [Entry], full: &[Entry]) {
        for entry in entries {
            let Some(current) = full
                .iter()
                .find(|candidate| candidate.kind == entry.kind && candidate.path == entry.path)
            else {
                continue;
            };
            let index = match entry.kind {
                EntryKind::FIELD => 3,
                EntryKind::VARIANT => 1,
                EntryKind::MEMBER => 0,
                _ => continue,
            };

            Self::set_attribute(entry, index, current.attribute(index).clone());
        }
    }

    fn set_attribute(entry: &mut Entry, index: usize, value: Json) {
        if entry.attributes.len() <= index {
            entry.attributes.resize(index + 1, Json::Null);
        }

        entry.attributes[index] = value;
    }

    fn write_item_tags(&mut self, path: &str, tags: &TagList) {
        Self::write_tags(self.schema, &mut self.entries, path, tags);
    }
}
