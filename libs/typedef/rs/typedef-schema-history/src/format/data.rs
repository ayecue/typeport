use std::path::Path;

use serde_json::{Number, Value as Json};
use typedef_schema_definition::{
    ConversionMode, EntryKind, FillSource, Literal, Rename, Rule, RuleSet, Version,
    VersionMigration,
};

use super::{
    HistoryReader, HistoryWriter, ItemMetadata, MajorFooter, OrdinaryTag, OrdinaryTagDeclaration,
};
use crate::{Entry, HistoryError, HistoryForm, LiteralData, TypeCode, VersionLock, VersionRecord};

const FORMAT_4: u8 = 4;
const MAGIC: &[u8; 3] = b"TDH";
const LOCK: u8 = 1;
const HAS_MIGRATION: u8 = 2;
const FOOTER_VERSION: u8 = 1;

/// `M.data`: length-delimited records followed by unhashed newest-version metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct MajorData {
    pub major: u16,
    pub files: Vec<VersionRecord>,
    pub footer: MajorFooter,
}

impl MajorData {
    pub const EXTENSION: &'static str = "data";

    #[must_use]
    pub fn file_name(major: u16) -> String {
        format!("{major}.{}", Self::EXTENSION)
    }

    #[must_use]
    pub fn parse_file_name(name: &str) -> Option<u16> {
        let (stem, extension) = name.rsplit_once('.')?;

        (extension == Self::EXTENSION)
            .then(|| stem.parse().ok())
            .flatten()
    }

    pub fn parse(file: &Path, bytes: &[u8]) -> Result<Self, HistoryError> {
        let mut reader = HistoryReader::new(file, bytes);

        if reader.read_slice(3)? != MAGIC {
            return Err(reader.error("expected the `TDH` header"));
        }

        let format = reader.read_u8()?;
        let major = reader.read_u16()?;

        if format != FORMAT_4 {
            return Err(reader.error(&format!("expected format {FORMAT_4}")));
        }

        let record_length = reader.read_count()?;
        let record_bytes = reader.read_slice(record_length)?;
        let mut record_reader = HistoryReader::new(file, record_bytes);
        let files = record_reader.read_records(major)?;
        let footer_length = reader.read_count()?;
        let footer_bytes = reader.read_slice(footer_length)?;

        if !reader.is_empty() {
            return Err(reader.error("bytes follow the footer"));
        }

        let mut footer_reader = HistoryReader::new(file, footer_bytes);
        let footer = footer_reader.read_footer()?;

        if !footer_reader.is_empty() {
            return Err(footer_reader.error("bytes follow the footer content"));
        }

        Ok(Self {
            major,
            files,
            footer,
        })
    }

    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut records = HistoryWriter::new();
        let mut previous = None;

        for file in &self.files {
            let body = file.encode_body();
            let hash = file
                .lock
                .map_or_else(|| file.compute_hash(previous), |lock| lock.hash);
            let mut flags = 0;

            if file.lock.is_some() {
                flags |= LOCK;
            }

            if file.migration.is_some() {
                flags |= HAS_MIGRATION;
            }

            records.write_u16(file.version.minor);
            records.write_u8(match file.form() {
                HistoryForm::Model => 0,
                HistoryForm::Patch => 1,
            });
            records.write_u8(flags);
            records.write_varuint(u64::from(file.encoding_revision));
            records.write_u32(hash);
            records.write_bytes(&body);
            previous = Some(hash);
        }

        let records = records.into_bytes();
        let footer = self.footer.encode();
        let mut writer = HistoryWriter::new();

        writer.write_bytes(MAGIC);
        writer.write_u8(FORMAT_4);
        writer.write_u16(self.major);
        writer.write_count(records.len());
        writer.write_bytes(&records);
        writer.write_count(footer.len());
        writer.write_bytes(&footer);

        writer.into_bytes()
    }
}

impl VersionRecord {
    #[must_use]
    pub fn encode_entries(&self) -> Vec<u8> {
        let mut writer = HistoryWriter::new();

        writer.write_entries(&self.entries);

        writer.into_bytes()
    }

    #[must_use]
    pub fn encode_migration(&self) -> Option<Vec<u8>> {
        self.migration.as_ref().map(|migration| {
            let mut writer = HistoryWriter::new();

            writer.write_migration(migration);

            writer.into_bytes()
        })
    }

    fn encode_body(&self) -> Vec<u8> {
        let mut writer = HistoryWriter::new();

        writer.write_entries(&self.entries);
        if let Some(migration) = &self.migration {
            writer.write_migration(migration);
        }

        writer.into_bytes()
    }

    /// Chained after the hash `previous` of the previous version of the major.
    #[must_use]
    pub fn compute_hash(&self, previous: Option<u32>) -> u32 {
        let mut writer = HistoryWriter::new();

        if let Some(hash) = previous {
            writer.write_u32(hash);
        }

        writer.write_varuint(u64::from(self.encoding_revision));
        writer.write_bytes(&self.encode_body());

        writer
            .into_bytes()
            .iter()
            .fold(2_166_136_261, |hash, byte| {
                (hash ^ u32::from(*byte)).wrapping_mul(16_777_619)
            })
    }
}

impl HistoryReader<'_> {
    fn read_records(&mut self, major: u16) -> Result<Vec<VersionRecord>, HistoryError> {
        let mut files = Vec::new();

        while !self.is_empty() {
            let minor = self.read_u16()?;
            let form = match self.read_u8()? {
                0 => HistoryForm::Model,
                1 => HistoryForm::Patch,
                _ => return Err(self.error("an unknown record form")),
            };
            let flags = self.read_u8()?;

            if flags & !(LOCK | HAS_MIGRATION) != 0 {
                return Err(self.error("unknown record flags"));
            }

            let encoding_revision = self
                .read_varuint()?
                .try_into()
                .map_err(|_| self.error("an encoding revision exceeds u32"))?;
            let hash = self.read_u32()?;
            let version = Version::new(major, minor);

            if form != HistoryForm::from_version(version) {
                return Err(self.error(&format!(
                    "{version} is a {}; a major's first version is its model and every later one a patch",
                    form.describe()
                )));
            }

            let count = self.read_count()?;
            let mut entries = Vec::with_capacity(count.min(self.unread_len()));

            for _ in 0..count {
                entries.push(self.read_entry()?);
            }

            let migration = if flags & HAS_MIGRATION != 0 {
                Some(self.read_migration()?)
            } else {
                None
            };

            files.push(VersionRecord {
                version,
                lock: (flags & LOCK != 0).then_some(VersionLock { hash }),
                entries,
                migration,
                encoding_revision,
            });
        }

        if files.is_empty() {
            return Err(self.error("the file contains no version"));
        }

        Ok(files)
    }

    fn read_entry(&mut self) -> Result<Entry, HistoryError> {
        let kind = EntryKind(self.read_u8()?);
        let path = self.read_text()?;
        let count = self.read_count()?;
        let mut attributes = Vec::with_capacity(count.min(self.unread_len()));

        for _ in 0..count {
            attributes.push(self.read_attribute()?);
        }

        let entry = Entry {
            kind,
            path,
            attributes,
        };

        entry.normalize_literals()
    }

    fn read_attribute(&mut self) -> Result<Json, HistoryError> {
        Ok(match self.read_u8()? {
            0 => Json::Null,
            1 => Json::Bool(false),
            2 => Json::Bool(true),
            3 => Json::from(self.read_zigzag()?),
            4 => Json::from(self.read_varuint()?),
            5 => {
                let value = self.read_f64()?;

                Json::Number(
                    Number::from_f64(value)
                        .ok_or_else(|| self.error(&format!("{value} is not a finite number")))?,
                )
            }
            6 => Json::String(self.read_text()?),
            7 => {
                let count = self.read_count()?;
                let mut items = Vec::with_capacity(count.min(self.unread_len()));

                for _ in 0..count {
                    items.push(self.read_attribute()?);
                }

                Json::Array(items)
            }
            _ => return Err(self.error("an unknown attribute kind")),
        })
    }

    fn read_migration(&mut self) -> Result<VersionMigration, HistoryError> {
        let count = self.read_count()?;
        let mut renames = Vec::with_capacity(count.min(self.unread_len()));

        for _ in 0..count {
            renames.push(Rename {
                kind: EntryKind(self.read_u8()?),
                path: self.read_text()?,
                previous_name: self.read_text()?,
            });
        }

        Ok(VersionMigration {
            renames,
            up: self.read_rule_set()?,
            down: self.read_rule_set()?,
        })
    }

    fn read_rule_set(&mut self) -> Result<RuleSet, HistoryError> {
        let mode = match self.read_u8()? {
            0 => ConversionMode::Automatic,
            1 => ConversionMode::Manual,
            2 => ConversionMode::Unavailable,
            _ => return Err(self.error("an unknown conversion mode")),
        };
        let count = self.read_count()?;
        let mut rules = Vec::with_capacity(count.min(self.unread_len()));

        for _ in 0..count {
            let kind = self.read_u8()?;
            let path = self.read_text()?;

            rules.push(match kind {
                0 => Rule::Fill {
                    path,
                    source: self.read_fill()?,
                },
                1 => Rule::Map {
                    path,
                    target: self.read_text()?,
                },
                2 => Rule::Drop { path },
                3 => Rule::Manual { path },
                4 => Rule::Unavailable { path },
                _ => return Err(self.error("an unknown migration rule")),
            });
        }

        Ok(RuleSet { mode, rules })
    }

    fn read_fill(&mut self) -> Result<FillSource, HistoryError> {
        Ok(match self.read_u8()? {
            0 => FillSource::Constant(self.read_fill_literal()?),
            1 => FillSource::Copy(self.read_text()?),
            2 => {
                let field = self.read_text()?;
                let count = self.read_count()?;
                let mut values = Vec::with_capacity(count.min(self.unread_len()));

                for _ in 0..count {
                    values.push((self.read_fill_literal()?, self.read_fill_literal()?));
                }

                FillSource::Map { field, values }
            }
            _ => return Err(self.error("an unknown fill source")),
        })
    }

    fn read_fill_literal(&mut self) -> Result<Literal, HistoryError> {
        let json = self.read_attribute()?;

        LiteralData::decode(&json).ok_or_else(|| self.error("expected fill literal data"))
    }

    fn read_footer(&mut self) -> Result<MajorFooter, HistoryError> {
        if self.read_u8()? != FOOTER_VERSION {
            return Err(self.error("an unknown footer version"));
        }

        let declaration_count = self.read_count()?;
        let mut ordinary_tag_declarations = Vec::with_capacity(declaration_count);

        for _ in 0..declaration_count {
            let name = self.read_text()?;
            let type_json = self.read_attribute()?;
            let ty = if type_json.is_null() {
                None
            } else {
                Some(
                    TypeCode::decode(&type_json)
                        .ok_or_else(|| self.error("an invalid footer tag type"))?,
                )
            };
            let place_count = self.read_count()?;
            let mut places = Vec::with_capacity(place_count);

            for _ in 0..place_count {
                places.push(self.read_text()?);
            }

            let repeatable = match self.read_u8()? {
                0 => false,
                1 => true,
                _ => return Err(self.error("an invalid footer repeatable flag")),
            };

            ordinary_tag_declarations.push(OrdinaryTagDeclaration {
                docs: self.read_docs()?,
                name,
                ty,
                places,
                repeatable,
            });
        }

        let item_count = self.read_count()?;
        let mut items = Vec::with_capacity(item_count);

        for _ in 0..item_count {
            let path = self.read_text()?;
            let docs = self.read_docs()?;
            let tag_count = self.read_count()?;
            let mut ordinary_tags = Vec::with_capacity(tag_count);

            for _ in 0..tag_count {
                let name = self.read_text()?;
                let value = match self.read_u8()? {
                    0 => None,
                    1 => {
                        let json = self.read_attribute()?;

                        Some(
                            LiteralData::decode(&json)
                                .ok_or_else(|| self.error("invalid footer tag literal data"))?,
                        )
                    }
                    _ => return Err(self.error("an invalid footer tag value flag")),
                };

                ordinary_tags.push(OrdinaryTag { name, value });
            }

            items.push(ItemMetadata {
                path,
                docs,
                ordinary_tags,
            });
        }

        let extension_length = self.read_count()?;
        let extension = self.read_slice(extension_length)?.to_vec();
        let model_hash = if self.is_empty() { 0 } else { self.read_u32()? };

        Ok(MajorFooter {
            ordinary_tag_declarations,
            items,
            extension,
            model_hash,
        })
    }

    fn read_docs(&mut self) -> Result<Vec<String>, HistoryError> {
        let count = self.read_count()?;
        let mut docs = Vec::with_capacity(count.min(self.unread_len()));

        for _ in 0..count {
            docs.push(self.read_text()?);
        }

        Ok(docs)
    }
}

impl HistoryWriter {
    fn write_entries(&mut self, entries: &[Entry]) {
        self.write_count(entries.len());
        for entry in entries {
            self.write_u8(entry.kind.0);
            self.write_text(&entry.path);
            self.write_count(entry.attributes.len());
            for attribute in &entry.attributes {
                self.write_attribute(attribute);
            }
        }
    }

    fn write_attribute(&mut self, value: &Json) {
        match value {
            Json::Null => self.write_u8(0),
            Json::Bool(false) => self.write_u8(1),
            Json::Bool(true) => self.write_u8(2),
            Json::Number(number) => match (number.as_u64(), number.as_i64()) {
                (Some(value), _) => {
                    self.write_u8(4);
                    self.write_varuint(value);
                }
                (None, Some(value)) => {
                    self.write_u8(3);
                    self.write_zigzag(value);
                }
                (None, None) => {
                    self.write_u8(5);
                    self.write_f64(number.as_f64().unwrap_or_default());
                }
            },
            Json::String(text) => {
                self.write_u8(6);
                self.write_text(text);
            }
            Json::Array(items) => {
                self.write_u8(7);
                self.write_count(items.len());
                for item in items {
                    self.write_attribute(item);
                }
            }
            Json::Object(_) => unreachable!("history entries have no objects"),
        }
    }

    fn write_migration(&mut self, migration: &VersionMigration) {
        self.write_count(migration.renames.len());
        for rename in &migration.renames {
            self.write_u8(rename.kind.0);
            self.write_text(&rename.path);
            self.write_text(&rename.previous_name);
        }

        self.write_rule_set(&migration.up);
        self.write_rule_set(&migration.down);
    }

    fn write_rule_set(&mut self, rules: &RuleSet) {
        self.write_u8(match rules.mode {
            ConversionMode::Automatic => 0,
            ConversionMode::Manual => 1,
            ConversionMode::Unavailable => 2,
        });
        self.write_count(rules.rules.len());
        for rule in &rules.rules {
            match rule {
                Rule::Fill { path, source } => {
                    self.write_u8(0);
                    self.write_text(path);
                    self.write_fill(source);
                }
                Rule::Map { path, target } => {
                    self.write_u8(1);
                    self.write_text(path);
                    self.write_text(target);
                }
                Rule::Drop { path } => {
                    self.write_u8(2);
                    self.write_text(path);
                }
                Rule::Manual { path } => {
                    self.write_u8(3);
                    self.write_text(path);
                }
                Rule::Unavailable { path } => {
                    self.write_u8(4);
                    self.write_text(path);
                }
            }
        }
    }

    fn write_fill(&mut self, source: &FillSource) {
        match source {
            FillSource::Constant(literal) => {
                self.write_u8(0);
                self.write_attribute(&LiteralData::encode(literal));
            }
            FillSource::Copy(field) => {
                self.write_u8(1);
                self.write_text(field);
            }
            FillSource::Map { field, values } => {
                self.write_u8(2);
                self.write_text(field);
                self.write_count(values.len());
                for (from, to) in values {
                    self.write_attribute(&LiteralData::encode(from));
                    self.write_attribute(&LiteralData::encode(to));
                }
            }
        }
    }

    fn write_docs(&mut self, docs: &[String]) {
        self.write_count(docs.len());
        for line in docs {
            self.write_text(line);
        }
    }
}

impl Entry {
    fn normalize_literals(mut self) -> Result<Self, HistoryError> {
        let positions: &[usize] = match self.kind {
            EntryKind::CONSTANT | EntryKind::TAG_VALUE => &[1],
            EntryKind::FIELD => &[2],
            _ => &[],
        };

        for &index in positions {
            if self.attribute(index).is_null() {
                continue;
            }

            let literal = LiteralData::decode(self.attribute(index))
                .ok_or_else(|| HistoryError::reject_entry(&self.path, "expected literal data"))?;

            self.attributes[index] = LiteralData::encode(&literal);
        }

        Ok(self)
    }
}

impl MajorFooter {
    fn encode(&self) -> Vec<u8> {
        let mut writer = HistoryWriter::new();

        writer.write_u8(FOOTER_VERSION);
        writer.write_count(self.ordinary_tag_declarations.len());
        for declaration in &self.ordinary_tag_declarations {
            writer.write_text(&declaration.name);
            match &declaration.ty {
                Some(ty) => writer.write_attribute(&TypeCode::encode(ty)),
                None => writer.write_attribute(&Json::Null),
            }

            writer.write_count(declaration.places.len());
            for place in &declaration.places {
                writer.write_text(place);
            }

            writer.write_u8(u8::from(declaration.repeatable));
            writer.write_docs(&declaration.docs);
        }

        writer.write_count(self.items.len());
        for item in &self.items {
            writer.write_text(&item.path);
            writer.write_docs(&item.docs);
            writer.write_count(item.ordinary_tags.len());
            for tag in &item.ordinary_tags {
                writer.write_text(&tag.name);

                match &tag.value {
                    Some(value) => {
                        writer.write_u8(1);
                        writer.write_attribute(&LiteralData::encode(value));
                    }
                    None => writer.write_u8(0),
                }
            }
        }

        writer.write_count(self.extension.len());
        writer.write_bytes(&self.extension);
        writer.write_u32(self.model_hash);

        writer.into_bytes()
    }
}
