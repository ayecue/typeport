use duplex_protocol::{Definition, Role};
use serde::de::DeserializeOwned;
use typedef_schema::{
    AdditionTable, CURRENT_ENCODING_REVISION, MinorVersionTable, Schema, TypeMigration,
};

use crate::{CodecSet, FolderName, GenerationError, OutputFile, Support};

/// `major` is set for an older major; the newest major's module is unversioned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleName {
    pub name: FolderName,
    pub major: Option<u16>,
}

impl ModuleName {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: FolderName::new(name),
            major: None,
        }
    }

    #[must_use]
    pub fn with_major(mut self, major: u16) -> Self {
        self.major = Some(major);

        self
    }
}

#[derive(Debug, Clone)]
pub struct SchemaModule<'a> {
    pub module: ModuleName,
    /// What the generated-code header names as the source, such as `ruler 1.1`.
    pub source: String,
    pub schema: &'a Schema,
    pub additions: &'a AdditionTable,
    /// The minor of the schema's version: the newest minor of its major, or 0 for a schema without history.
    pub minor: u16,
    pub encoding_revision: Option<u32>,
    pub codecs: CodecSet,
    /// The schemas the schema imports, by the names its `use` lines give them.
    pub imports: Vec<FolderName>,
}

impl<'a> SchemaModule<'a> {
    #[must_use]
    pub fn new(
        module: ModuleName,
        schema: &'a Schema,
        additions: &'a AdditionTable,
        source: impl Into<String>,
    ) -> Self {
        Self {
            module,
            source: source.into(),
            schema,
            additions,
            minor: 0,
            encoding_revision: None,
            codecs: CodecSet::default(),
            imports: Self::list_imports(schema),
        }
    }

    /// For a schema without history, `additions` is empty.
    #[must_use]
    pub fn from_schema(module: ModuleName, schema: &'a Schema, source: impl Into<String>) -> Self {
        static NO_ADDITIONS: AdditionTable = AdditionTable::EMPTY;

        Self::new(module, schema, &NO_ADDITIONS, source)
    }

    #[must_use]
    pub fn with_codecs(mut self, codecs: CodecSet) -> Self {
        self.codecs = codecs;

        self
    }

    #[must_use]
    pub fn with_minor(mut self, minor: u16) -> Self {
        self.minor = minor;

        self
    }

    #[must_use]
    pub fn with_encoding_revision(mut self, encoding_revision: u32) -> Self {
        self.encoding_revision = Some(encoding_revision);

        self
    }

    #[must_use]
    pub fn list_imports(schema: &Schema) -> Vec<FolderName> {
        schema
            .imports()
            .iter()
            .map(|import| FolderName::from_import(&import.name))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct ProtocolModule<'a> {
    pub module: ModuleName,
    pub source: String,
    pub versions: MinorVersionTable<'a, Definition>,
    pub role: Role,
    pub imports: Vec<FolderName>,
}

impl<'a> ProtocolModule<'a> {
    #[must_use]
    pub fn new(
        module: ModuleName,
        versions: MinorVersionTable<'a, Definition>,
        role: Role,
        source: impl Into<String>,
    ) -> Self {
        Self {
            module,
            source: source.into(),
            versions,
            role,
            imports: SchemaModule::list_imports(versions.latest().definition.schema()),
        }
    }

    /// Typeport 0.6 locked versions with binary encoding revision 0, which the generators don't support.
    pub fn verify_encoding_revision(&self) -> Result<(), GenerationError> {
        let latest = self.versions.latest();
        let revision = latest.encoding_revision;

        if revision == CURRENT_ENCODING_REVISION {
            return Ok(());
        }

        Err(GenerationError::Definition(format!(
            "{} {}: binary encoding revision {revision} is not supported; only revision {CURRENT_ENCODING_REVISION} is available",
            self.module.name.as_str(),
            latest.version
        )))
    }

    /// What the generated-code header names: the source and the role, such as `login 1.0 for the client
    /// (member)`, with the peer's name where it differs from the role's.
    #[must_use]
    pub fn describe(&self) -> String {
        format!("{} for the {}", self.source, self.describe_role())
    }

    fn describe_role(&self) -> String {
        let role = self.role.keyword();
        let peer = self
            .versions
            .latest()
            .definition
            .protocol()
            .map(|protocol| protocol.find_peer(self.role).name.to_lowercase())
            .filter(|peer| peer != role);

        match peer {
            Some(peer) => format!("{role} ({peer})"),
            None => role.to_owned(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SchemaMigrationModule<'a> {
    pub older: SchemaModule<'a>,
    pub newer: SchemaModule<'a>,
    pub migration: &'a TypeMigration<'a>,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct ProtocolMigrationModule<'a> {
    pub older: ProtocolModule<'a>,
    pub newer: ProtocolModule<'a>,
    pub source: String,
    /// When true, all conversions default to manual stubs rather than `.history` auto-fill rules.
    pub manual: bool,
}

impl ProtocolMigrationModule<'_> {
    /// What the generated-code header names, as [`ProtocolModule::describe`] does.
    #[must_use]
    pub fn describe(&self) -> String {
        format!("{} for the {}", self.source, self.newer.describe_role())
    }
}

/// [`crate::LanguageFolderGenerator`] calls this trait after loading a target's folders.
pub trait DefinitionGenerator: Send + Sync + 'static {
    /// The language's options: a target's `[target.options]` table deserialises into them.
    type Options: DeserializeOwned + Default;

    fn name(&self) -> &'static str;

    fn describe_support(&self) -> Support;

    /// The file of a schema or protocol module, relative to the output folder.
    fn name_file(&self, module: &ModuleName, options: &Self::Options) -> String;

    fn generate_schema(
        &self,
        module: &SchemaModule<'_>,
        options: &Self::Options,
    ) -> Result<Vec<OutputFile>, GenerationError>;

    fn generate_protocol(
        &self,
        module: &ProtocolModule<'_>,
        options: &Self::Options,
    ) -> Result<Vec<OutputFile>, GenerationError>;

    /// Called once per target, before its folders.
    fn generate_target_files(
        &self,
        _options: &Self::Options,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(Vec::new())
    }

    fn generate_schema_migration(
        &self,
        _migration: &SchemaMigrationModule<'_>,
        _options: &Self::Options,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Err(GenerationError::reject_by_language(
            self.name(),
            "has no schema migrations",
        ))
    }

    fn generate_protocol_migration(
        &self,
        _migration: &ProtocolMigrationModule<'_>,
        _options: &Self::Options,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Err(GenerationError::reject_by_language(
            self.name(),
            "has no protocol migrations",
        ))
    }
}
