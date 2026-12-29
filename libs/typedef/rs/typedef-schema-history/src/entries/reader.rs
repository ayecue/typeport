use std::collections::HashMap;

use serde_json::Value as Json;
use typedef_schema_definition::{
    Constant, DocumentationRef, Field, Import, ImportRequirement, ImportResolver, Literal, Member,
    Payload, Schema, SchemaBuilder, Span, Tag, TagDeclaration, TagList, TagPlace, TypeDeclaration,
    TypeKind, TypeRef, Variant,
};

use crate::{Entry, EntryKind, HistoryError, ItemMetadata, LiteralData, MajorFooter, TypeCode};

pub trait SchemaEntryExtension {
    fn accept_field(&mut self, _parent: &str, field: Field) -> Result<Option<Field>, HistoryError> {
        Ok(Some(field))
    }

    fn accept_tag(&mut self, _path: &str, _tag: &Tag) -> Result<bool, HistoryError> {
        Ok(false)
    }

    fn tag_place(&self, _keyword: &str) -> Option<TagPlace> {
        None
    }
}

struct NoSchemaEntryExtension;

impl SchemaEntryExtension for NoSchemaEntryExtension {}

pub struct SchemaEntryReader<'e> {
    entries: &'e [Entry],
    footer: &'e MajorFooter,
    footer_items: HashMap<&'e str, (usize, &'e ItemMetadata)>,
    builder: SchemaBuilder,
}

impl<'e> SchemaEntryReader<'e> {
    #[must_use]
    pub fn new(entries: &'e [Entry], footer: &'e MajorFooter) -> Self {
        let mut footer_items = HashMap::with_capacity(footer.items.len());

        for (index, item) in footer.items.iter().enumerate() {
            footer_items
                .entry(item.path.as_str())
                .or_insert((index, item));
        }

        Self {
            entries,
            footer,
            footer_items,
            builder: SchemaBuilder::default(),
        }
    }

    pub fn read<R: ImportResolver>(self, resolver: &mut R) -> Result<Schema, HistoryError> {
        self.read_with_extension(resolver, &mut NoSchemaEntryExtension)
    }

    pub fn read_with_extension<R: ImportResolver, E: SchemaEntryExtension>(
        mut self,
        resolver: &mut R,
        extension: &mut E,
    ) -> Result<Schema, HistoryError> {
        self.read_ordinary_tag_declarations(extension)?;

        for entry in self.entries {
            match entry.kind {
                EntryKind::IMPORT => self.read_import(entry)?,
                EntryKind::TAG_DECLARATION => self.read_tag_declaration(entry, extension)?,
                EntryKind::CONSTANT => self.read_constant(entry)?,
                EntryKind::STRUCT | EntryKind::UNION | EntryKind::ENUMERATION => {
                    self.read_type(entry)?;
                }
                _ => {}
            }
        }

        let mut field_orders = std::collections::HashMap::new();

        for entry in self.entries {
            match entry.kind {
                EntryKind::VARIANT => self.read_variant(entry)?,
                EntryKind::MEMBER => self.read_member(entry)?,
                EntryKind::FIELD => {
                    let parent = entry.parent_path().unwrap_or("");
                    let order = field_orders.entry(parent.to_owned()).or_insert(0);
                    let field = self.read_field(entry, *order)?;

                    *order += 1;
                    if let Some(field) = extension.accept_field(parent, field)? {
                        self.attach_field(parent, field)?;
                    }
                }
                _ => {}
            }
        }

        for entry in self.entries {
            if entry.kind == EntryKind::TAG_VALUE {
                self.read_tag_value(entry, extension)?;
            }
        }

        let footer_items = &self.footer_items;

        self.builder
            .schema_mut()
            .types_mut()
            .sort_by_key(|declaration| {
                footer_items
                    .get(declaration.name.as_str())
                    .map_or(usize::MAX, |&(index, _)| index)
            });
        self.builder
            .schema_mut()
            .constants_mut()
            .sort_by_key(|constant| {
                footer_items
                    .get(constant.name.as_str())
                    .map_or(usize::MAX, |&(index, _)| index)
            });

        self.builder
            .link_imports(resolver)
            .map_err(|error| HistoryError::reject_entry("imports", &error.message))?;
        self.builder.add_overlays();

        Ok(self.builder.into_schema())
    }

    pub fn read_field(
        &mut self,
        entry: &Entry,
        fallback_order: u32,
    ) -> Result<Field, HistoryError> {
        let (optional, flatten) = super::SchemaEntryWriter::read_field_flags(entry);
        let default = Self::read_optional_literal(entry, 2)?;
        let order = Self::read_position(entry, 3, fallback_order)?;

        let (docs, tags) = self.docs_and_tags(&entry.path);

        Ok(Field {
            id: self.builder.allocate_field_id(),
            docs,
            tags,
            name: entry.name().to_owned(),
            order,
            previous_name: None,
            optional,
            flatten,
            ty: Self::read_type_code(entry, 0)?,
            default,
            fill: None,
            origin_minor: None,
            span: Span::default(),
        })
    }

    #[must_use]
    pub fn item(&self, path: &str) -> Option<&'e ItemMetadata> {
        self.footer_items.get(path).map(|&(_, item)| item)
    }

    fn read_ordinary_tag_declarations<E: SchemaEntryExtension>(
        &mut self,
        extension: &E,
    ) -> Result<(), HistoryError> {
        for declaration in &self.footer.ordinary_tag_declarations {
            let places = declaration
                .places
                .iter()
                .map(|keyword| {
                    TagPlace::SCHEMA
                        .into_iter()
                        .find(|place| TagPlace::keyword(*place) == keyword)
                        .or_else(|| extension.tag_place(keyword))
                        .ok_or_else(|| {
                            HistoryError::reject_entry(&declaration.name, "an unknown tag place")
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;

            self.builder.push_tag(TagDeclaration {
                docs: DocumentationRef::from_lines(declaration.docs.clone()),
                name: declaration.name.clone(),
                ty: declaration.ty.clone(),
                places,
                repeatable: declaration.repeatable,
                is_const: false,
                origin: None,
                span: Span::default(),
            });
        }

        Ok(())
    }

    fn read_import(&mut self, entry: &Entry) -> Result<(), HistoryError> {
        let major = u16::try_from(Self::read_number(entry, 0)?)
            .map_err(|_| HistoryError::reject_entry(&entry.path, "an import major exceeds u16"))?;
        let minor = u16::try_from(Self::read_number(entry, 1)?)
            .map_err(|_| HistoryError::reject_entry(&entry.path, "an import minor exceeds u16"))?;
        let version = typedef_schema_definition::Version::new(major, minor);

        if entry.path == typedef_schema_definition::TYPEDEF_SCHEMA {
            self.builder.use_typedef(Span::default());

            return Ok(());
        }

        let alias = match entry.attribute(2) {
            Json::Null => None,
            Json::String(alias) => Some(alias.clone()),
            _ => {
                return Err(HistoryError::reject_entry(
                    &entry.path,
                    "an invalid import alias",
                ));
            }
        };

        self.builder.push_import(Import {
            name: entry.path.clone(),
            requirement: ImportRequirement::Exact(version),
            version,
            alias,
            span: Span::default(),
        });

        Ok(())
    }

    fn read_tag_declaration<E: SchemaEntryExtension>(
        &mut self,
        entry: &Entry,
        extension: &E,
    ) -> Result<(), HistoryError> {
        let ty = Self::read_optional_type(entry, 0)?;
        let places = entry
            .attribute(1)
            .as_array()
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "expected tag places"))?
            .iter()
            .map(|place| {
                let keyword = place.as_str().unwrap_or_default();

                TagPlace::SCHEMA
                    .into_iter()
                    .find(|candidate| TagPlace::keyword(*candidate) == keyword)
                    .or_else(|| extension.tag_place(keyword))
                    .ok_or_else(|| HistoryError::reject_entry(&entry.path, "an unknown tag place"))
            })
            .collect::<Result<Vec<_>, _>>()?;

        self.builder.push_tag(TagDeclaration {
            docs: DocumentationRef::default(),
            name: entry.path.clone(),
            ty,
            places,
            repeatable: Self::read_number(entry, 2)? != 0,
            is_const: true,
            origin: None,
            span: Span::default(),
        });

        Ok(())
    }

    fn read_constant(&mut self, entry: &Entry) -> Result<(), HistoryError> {
        self.builder.push_constant(Constant {
            docs: DocumentationRef::from_lines(
                self.item(&entry.path)
                    .map(|item| item.docs.clone())
                    .unwrap_or_default(),
            ),
            name: entry.path.clone(),
            ty: Self::read_type_code(entry, 0)?,
            value: Self::read_optional_literal(entry, 1)?.ok_or_else(|| {
                HistoryError::reject_entry(&entry.path, "a missing constant value")
            })?,
            origin: None,
            span: Span::default(),
        });

        Ok(())
    }

    fn read_type(&mut self, entry: &Entry) -> Result<(), HistoryError> {
        let kind = match entry.kind {
            EntryKind::STRUCT => TypeKind::Struct {
                parent: match entry.attribute(0) {
                    Json::Null => None,
                    Json::String(parent) => Some(parent.clone()),
                    _ => return Err(HistoryError::reject_entry(&entry.path, "an invalid parent")),
                },
                fields: Vec::new(),
            },
            EntryKind::UNION => TypeKind::Union(Vec::new()),
            EntryKind::ENUMERATION => TypeKind::Enumeration(Vec::new()),
            _ => unreachable!(),
        };

        let (docs, tags) = self.docs_and_tags(&entry.path);

        self.builder.push_type(TypeDeclaration {
            docs,
            tags,
            name: entry.path.clone(),
            previous_name: None,
            kind,
            overlay: None,
            origin: None,
            span: Span::default(),
        });

        Ok(())
    }

    fn read_variant(&mut self, entry: &Entry) -> Result<(), HistoryError> {
        let union = entry
            .parent_path()
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "a variant without a union"))?;
        let payload = match entry.attribute(0) {
            Json::Null => Payload::Unit,
            Json::Number(number) if number.as_u64() == Some(0) => Payload::Fields(Vec::new()),
            json => Payload::Value(
                TypeCode::decode(json)
                    .ok_or_else(|| HistoryError::reject_entry(&entry.path, "an invalid payload"))?,
            ),
        };
        let index = self
            .builder
            .schema()
            .find_declaration(union)
            .and_then(|declaration| match &declaration.kind {
                TypeKind::Union(variants) => Some(u32::try_from(variants.len()).ok()?),
                _ => None,
            })
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "a missing union"))?;
        let index = Self::read_position(entry, 1, index)?;
        let (docs, tags) = self.docs_and_tags(&entry.path);
        let variant = Variant {
            id: self.builder.allocate_variant_id(),
            docs,
            tags,
            name: entry.name().to_owned(),
            index,
            previous_name: None,
            payload,
            origin_minor: None,
            span: Span::default(),
        };

        match &mut self
            .builder
            .schema_mut()
            .find_declaration_mut(union)
            .expect("the union was found")
            .kind
        {
            TypeKind::Union(variants) => variants.push(variant),
            _ => unreachable!(),
        }

        Ok(())
    }

    fn read_member(&mut self, entry: &Entry) -> Result<(), HistoryError> {
        let enumeration = entry
            .parent_path()
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "a member without an enum"))?;
        let position = self
            .builder
            .schema()
            .find_declaration(enumeration)
            .and_then(|declaration| match &declaration.kind {
                TypeKind::Enumeration(members) => Some(u32::try_from(members.len()).ok()?),
                _ => None,
            })
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "a missing enumeration"))?;
        let value = Self::read_position(entry, 0, position)?;
        let (docs, tags) = self.docs_and_tags(&entry.path);
        let member = Member {
            id: self.builder.allocate_member_id(),
            docs,
            tags,
            name: entry.name().to_owned(),
            previous_name: None,
            value: Some(value),
            origin_minor: None,
            span: Span::default(),
        };

        match &mut self
            .builder
            .schema_mut()
            .find_declaration_mut(enumeration)
            .expect("the enum was found")
            .kind
        {
            TypeKind::Enumeration(members) => members.push(member),
            _ => unreachable!(),
        }

        Ok(())
    }

    fn attach_field(&mut self, parent: &str, field: Field) -> Result<(), HistoryError> {
        if let Some(declaration) = self.builder.schema_mut().find_declaration_mut(parent)
            && let TypeKind::Struct { fields, .. } = &mut declaration.kind
        {
            let needs_sort = fields.last().is_some_and(|last| last.order > field.order);

            fields.push(field);
            if needs_sort {
                fields.sort_by_key(|field| field.order);
            }

            return Ok(());
        }

        let (union, variant) = parent
            .split_once('.')
            .ok_or_else(|| HistoryError::reject_entry(parent, "a missing field parent"))?;
        let declaration = self
            .builder
            .schema_mut()
            .find_declaration_mut(union)
            .ok_or_else(|| HistoryError::reject_entry(parent, "a missing field parent"))?;
        let TypeKind::Union(variants) = &mut declaration.kind else {
            return Err(HistoryError::reject_entry(
                parent,
                "a field parent that is not a union",
            ));
        };
        let variant = variants
            .iter_mut()
            .find(|candidate| candidate.name == variant)
            .ok_or_else(|| HistoryError::reject_entry(parent, "a missing variant"))?;
        let Payload::Fields(fields) = &mut variant.payload else {
            return Err(HistoryError::reject_entry(
                parent,
                "a variant without field payload",
            ));
        };
        let needs_sort = fields.last().is_some_and(|last| last.order > field.order);

        fields.push(field);
        if needs_sort {
            fields.sort_by_key(|field| field.order);
        }

        Ok(())
    }

    fn read_tag_value<E: SchemaEntryExtension>(
        &mut self,
        entry: &Entry,
        extension: &mut E,
    ) -> Result<(), HistoryError> {
        let name = entry
            .attribute(0)
            .as_str()
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "a missing tag name"))?;
        let tag = Tag {
            name: name.to_owned(),
            value: Self::read_optional_literal(entry, 1)?,
            span: Span::default(),
        };

        if extension.accept_tag(&entry.path, &tag)? {
            return Ok(());
        }

        self.find_tags_mut(&entry.path)
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "a missing tagged item"))?
            .push(tag);

        Ok(())
    }

    fn find_tags_mut(&mut self, path: &str) -> Option<&mut TagList> {
        let mut parts = path.split('.');
        let type_name = parts.next()?;
        let declaration = self.builder.schema_mut().find_declaration_mut(type_name)?;
        let Some(child_name) = parts.next() else {
            return Some(&mut declaration.tags);
        };

        match &mut declaration.kind {
            TypeKind::Struct { fields, .. } if parts.next().is_none() => fields
                .iter_mut()
                .find(|field| field.name == child_name)
                .map(|field| &mut field.tags),
            TypeKind::Union(variants) => {
                let variant = variants
                    .iter_mut()
                    .find(|variant| variant.name == child_name)?;

                match parts.next() {
                    None => Some(&mut variant.tags),
                    Some(field_name) if parts.next().is_none() => match &mut variant.payload {
                        Payload::Fields(fields) => fields
                            .iter_mut()
                            .find(|field| field.name == field_name)
                            .map(|field| &mut field.tags),
                        _ => None,
                    },
                    Some(_) => None,
                }
            }
            TypeKind::Enumeration(members) if parts.next().is_none() => members
                .iter_mut()
                .find(|member| member.name == child_name)
                .map(|member| &mut member.tags),
            _ => None,
        }
    }

    fn docs_and_tags(&self, path: &str) -> (DocumentationRef, TagList) {
        match self.item(path) {
            Some(item) => (
                DocumentationRef::from_lines(item.docs.clone()),
                TagList::from_tags(
                    item.ordinary_tags
                        .iter()
                        .map(|tag| Tag {
                            name: tag.name.clone(),
                            value: tag.value.clone(),
                            span: Span::default(),
                        })
                        .collect(),
                ),
            ),
            None => (
                DocumentationRef::from_lines(Vec::new()),
                TagList::from_tags(Vec::new()),
            ),
        }
    }

    fn read_type_code(entry: &Entry, index: usize) -> Result<TypeRef, HistoryError> {
        TypeCode::decode(entry.attribute(index))
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "expected a type"))
    }

    fn read_optional_type(entry: &Entry, index: usize) -> Result<Option<TypeRef>, HistoryError> {
        match entry.attribute(index) {
            Json::Null => Ok(None),
            json => TypeCode::decode(json)
                .map(Some)
                .ok_or_else(|| HistoryError::reject_entry(&entry.path, "expected a type")),
        }
    }

    fn read_optional_literal(entry: &Entry, index: usize) -> Result<Option<Literal>, HistoryError> {
        match entry.attribute(index) {
            Json::Null => Ok(None),
            json => LiteralData::decode(json)
                .map(Some)
                .ok_or_else(|| HistoryError::reject_entry(&entry.path, "expected literal data")),
        }
    }

    fn read_position(entry: &Entry, index: usize, fallback: u32) -> Result<u32, HistoryError> {
        match entry.attribute(index).as_u64() {
            Some(value) => u32::try_from(value).map_err(|_| {
                HistoryError::reject_entry(&entry.path, "a recorded position exceeds u32")
            }),
            None => Ok(fallback),
        }
    }

    fn read_number(entry: &Entry, index: usize) -> Result<u64, HistoryError> {
        entry
            .attribute(index)
            .as_u64()
            .ok_or_else(|| HistoryError::reject_entry(&entry.path, "expected a number"))
    }
}
