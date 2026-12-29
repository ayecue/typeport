use std::path::PathBuf;

use duplex_protocol::Role;

use crate::{CodecSet, GenerationError};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MigrationMode {
    /// Generate older majors and automatic/hybrid migration adapters from `.history` rules.
    #[default]
    Automatic,
    /// Generate older majors and manual-only adapter skeletons (ignoring `.history` auto-fill rules).
    Manual,
    /// Generate older-major bindings only (for hand-written migrations using `MigrationBuilder`).
    TypesOnly,
}

impl MigrationMode {
    pub fn parse(keyword: &str) -> Result<Self, String> {
        match keyword {
            "automatic" => Ok(Self::Automatic),
            "manual" => Ok(Self::Manual),
            "types" => Ok(Self::TypesOnly),
            _ => Err(format!(
                "unknown migration mode `{keyword}`; expected `automatic`, `manual`, or `types`"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub language: String,
    pub folders: Vec<PathBuf>,
    /// The folders imports are found in; empty for the parent folder of each folder.
    pub roots: Vec<PathBuf>,
    pub output: PathBuf,
    pub codecs: CodecSet,
    /// The major to generate; the newest when unset.
    pub major: Option<u16>,
    pub role: Option<Role>,
    /// Also the older majors and the migrations between them.
    pub migrations: bool,
    /// Controls how migration files are generated when `migrations` is enabled.
    pub migration_mode: MigrationMode,
    /// Explicit `(older_major, newer_major)` pairs to generate (supports direct `v1 -> vN` jumps).
    /// When empty, generates all adjacent pairs `(1, 2), ..., (major - 1, major)`.
    pub migration_pairs: Vec<(u16, u16)>,
    /// The language's options, which its generator deserialises.
    pub options: toml::Table,
}

impl Target {
    #[must_use]
    pub fn new(language: impl Into<String>, folders: Vec<PathBuf>, output: PathBuf) -> Self {
        Self {
            language: language.into(),
            folders,
            roots: Vec::new(),
            output,
            codecs: CodecSet::default(),
            major: None,
            role: None,
            migrations: false,
            migration_mode: MigrationMode::Automatic,
            migration_pairs: Vec::new(),
            options: toml::Table::new(),
        }
    }

    pub fn parse_role(keyword: &str) -> Result<Role, String> {
        Role::from_keyword(keyword).ok_or_else(|| {
            format!("unknown role `{keyword}`; the roles are `client` and `provider`")
        })
    }

    /// `NAME=VALUE` accepts a dotted TOML key and a TOML value, falling back to a string value.
    pub fn insert_option(&mut self, assignment: &str) -> Result<(), GenerationError> {
        let (name, value) = assignment.split_once('=').ok_or_else(|| {
            GenerationError::Definition(format!("`{assignment}`: expected NAME=VALUE"))
        })?;
        let table = format!("{name} = {value}")
            .parse::<toml::Table>()
            .or_else(|_| {
                format!("{name} = {}", toml::Value::String(value.to_owned())).parse::<toml::Table>()
            })
            .map_err(|error| GenerationError::Definition(format!("`{assignment}`: {error}")))?;

        Self::merge_table(&mut self.options, table);

        Ok(())
    }

    fn merge_table(table: &mut toml::Table, assignments: toml::Table) {
        for (key, value) in assignments {
            match (table.get_mut(&key), value) {
                (Some(toml::Value::Table(inner)), toml::Value::Table(values)) => {
                    Self::merge_table(inner, values);
                }
                (_, value) => {
                    table.insert(key, value);
                }
            }
        }
    }
}
