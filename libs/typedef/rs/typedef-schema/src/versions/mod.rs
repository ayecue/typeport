mod comparison;
mod error;
mod fingerprint;
mod import_minors;
mod names;
mod schema_additions;

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::path::{Path, PathBuf};

pub use comparison::{ComparisonMode, TypeComparison};
pub use error::{FolderFailure, VersionHistoryError};
pub use fingerprint::TypeFingerprint;
pub use import_minors::ImportMinorTable;
pub use names::NameFingerprint;
pub use schema_additions::SchemaAdditionRecorder;
pub use typedef_schema_definition::{AdditionTable, Version};

use crate::commit::{
    EntryKind, HistoryDefinition, HistoryError, HistoryFileError, HistoryFolder, MajorFooter,
};
use crate::error::DefinitionError;
use crate::library::SchemaLibrary;
use crate::migration::{Rename, VersionMigration, renames};
use crate::model::{Field, Import, Schema};

static EMPTY_MIGRATION: VersionMigration = VersionMigration::EMPTY;

pub trait VersionedDefinition: HistoryDefinition + Sized {
    const EXTENSION: &'static str;

    type AdditionTable: Debug + Clone + Default + PartialEq;

    fn parse(source: &str, library: &mut SchemaLibrary) -> Result<Self, DefinitionError>;

    fn read_entries(
        version: Version,
        entries: &[crate::commit::Entry],
        footer: &MajorFooter,
        status_footer: &MajorFooter,
        library: &mut SchemaLibrary,
    ) -> Result<Self, HistoryFileError>;

    fn add_entries(
        definition: &Self,
        additions: &mut Self::AdditionTable,
        entries: &[crate::commit::Entry],
        minor: u16,
    ) -> Result<(), HistoryFileError>;

    fn add_imports(
        definition: &Self,
        previous: Option<&Self::AdditionTable>,
        additions: &mut Self::AdditionTable,
        minor: u16,
    );

    fn compare(
        older: &Self,
        old_additions: &Self::AdditionTable,
        newer: &Self,
        minor: u16,
    ) -> Result<Self::AdditionTable, DefinitionError>;

    fn compute_fingerprint(&self, additions: &Self::AdditionTable) -> u32;

    fn compute_fingerprint_at_revision(
        &self,
        additions: &Self::AdditionTable,
        _encoding_revision: u32,
    ) -> u32 {
        self.compute_fingerprint(additions)
    }

    fn name_fingerprint(&self) -> u32;

    fn apply_model(&mut self, _model: &Self, _version: Version) {}

    fn set_previous_name(&mut self, rename: &Rename) -> Result<(), String>;

    fn find_schema(definition: &Self) -> &Schema;

    fn find_field_mut(&mut self, path: &str) -> Option<&mut Field>;

    /// Rename candidates among the language's own items, such as duplex messages: kind, removed path and added names.
    fn find_extension_renames(
        _older: &Self,
        _newer: &Self,
    ) -> Vec<(EntryKind, String, Vec<String>)> {
        Vec::new()
    }

    fn find_imports(definition: &Self) -> &[Import];
}

#[derive(Debug, Clone, PartialEq)]
pub struct DefinitionVersion<D: VersionedDefinition> {
    pub version: Version,
    pub encoding_revision: u32,
    pub definition: D,
    pub additions: D::AdditionTable,
    pub fingerprint: u32,
    pub name_fingerprint: u32,
}

/// Sorted by major and minor.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionHistory<D: VersionedDefinition> {
    name: String,
    versions: Vec<DefinitionVersion<D>>,
    footer: MajorFooter,
    /// Per major, how values of the previous major convert.
    migrations: BTreeMap<u16, VersionMigration>,
}

#[derive(Debug, PartialEq)]
pub struct MinorVersionTable<'v, D: VersionedDefinition> {
    versions: &'v [DefinitionVersion<D>],
    migration: Option<&'v VersionMigration>,
}

#[expect(clippy::expl_impl_clone_on_copy)]
impl<D: VersionedDefinition> Clone for MinorVersionTable<'_, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: VersionedDefinition> Copy for MinorVersionTable<'_, D> {}

impl<D: VersionedDefinition> VersionHistory<D> {
    /// Imports resolve in the folder's parent folder.
    pub fn load(folder: &Path) -> Result<Self, HistoryError>
    where
        D: VersionedDefinition,
    {
        SchemaLibrary::new(folder.parent().map(Path::to_owned)).load(folder)
    }

    pub fn from_sources(
        name: &str,
        sources: &[(Version, &str)],
    ) -> Result<Self, VersionHistoryError> {
        Self::from_sources_in(name, sources, &mut SchemaLibrary::default())
    }

    pub(crate) fn from_sources_in(
        name: &str,
        sources: &[(Version, &str)],
        library: &mut SchemaLibrary,
    ) -> Result<Self, VersionHistoryError> {
        let versions = Self::parse_sources(name, sources, library)?;

        Ok(Self {
            name: name.to_owned(),
            versions: Self::build(Path::new(name), name, versions)?,
            footer: MajorFooter::default(),
            migrations: BTreeMap::new(),
        })
    }

    pub(crate) fn from_history_in(
        name: &str,
        history: &HistoryFolder,
        library: &mut SchemaLibrary,
    ) -> Result<Self, HistoryFileError> {
        Self::from_history_parts_in(name, history, None, true, library)
    }

    pub(crate) fn from_history_parts_in(
        name: &str,
        history: &HistoryFolder,
        model_footer: Option<&MajorFooter>,
        include_open: bool,
        library: &mut SchemaLibrary,
    ) -> Result<Self, HistoryFileError> {
        let newest = if include_open {
            history.newest()
        } else {
            history.newest_release()
        }
        .ok_or_else(|| HistoryFileError::Folder {
            folder: history.folder().to_owned(),
            reason: "the history contains no versions".to_owned(),
        })?;
        let status_footer = model_footer
            .cloned()
            .or_else(|| history.footer(newest.version.major).cloned())
            .unwrap_or_default();
        let mut replay = history.replay(D::is_setting);
        let mut definitions = Vec::with_capacity(replay.len());
        let mut direct_additions = Vec::with_capacity(replay.len());
        let mut revisions = Vec::with_capacity(replay.len());
        let mut previous_additions: Option<D::AdditionTable> = None;
        let mut migrations = BTreeMap::new();

        for version in &mut replay {
            if !include_open && version.lock.is_none() {
                continue;
            }

            D::normalize_entries(&mut version.entries);

            let footer = if version.version == newest.version {
                model_footer.cloned().unwrap_or_else(|| {
                    history
                        .footer(version.version.major)
                        .cloned()
                        .unwrap_or_default()
                })
            } else {
                history
                    .footer(version.version.major)
                    .cloned()
                    .unwrap_or_default()
            };
            let definition = D::read_entries(
                version.version,
                &version.entries,
                &footer,
                &status_footer,
                library,
            )?;

            if let Some(migration) = &version.migration {
                migrations.insert(version.version, migration.clone());
            }

            let mut additions = if version.version.minor == 0 {
                D::AdditionTable::default()
            } else {
                previous_additions
                    .as_ref()
                    .expect("a previous minor")
                    .clone()
            };

            if version.version.minor > 0 {
                let patch = history
                    .files()
                    .iter()
                    .find(|file| file.version == version.version)
                    .expect("the replayed record");

                D::add_entries(
                    &definition,
                    &mut additions,
                    &patch.entries,
                    version.version.minor,
                )?;
            }

            D::add_imports(
                &definition,
                if version.version.minor == 0 {
                    None
                } else {
                    previous_additions.as_ref()
                },
                &mut additions,
                version.version.minor,
            );
            previous_additions = Some(additions.clone());
            direct_additions.push(additions);
            definitions.push((version.version, definition));
            revisions.push(version.encoding_revision);
        }

        Self::apply_migrations_to(name, &mut definitions, &migrations).map_err(|error| {
            HistoryFileError::Folder {
                folder: history.folder().to_owned(),
                reason: error.to_string(),
            }
        })?;

        let versions = Self::build_from_data(
            history.folder(),
            name,
            definitions,
            direct_additions,
            revisions,
        )
        .map_err(|error| HistoryFileError::Folder {
            folder: history.folder().to_owned(),
            reason: error.to_string(),
        })?;

        Ok(Self {
            name: name.to_owned(),
            versions,
            footer: status_footer,
            migrations: Self::collect_major_migrations(&migrations),
        })
    }

    fn parse_sources(
        name: &str,
        sources: &[(Version, &str)],
        library: &mut SchemaLibrary,
    ) -> Result<Vec<(Version, D)>, VersionHistoryError> {
        let folder = Path::new(name);
        let mut versions = Vec::new();

        for (version, source) in sources {
            let file = Self::resolve_file(folder, *version);
            let definition = D::parse(source, library)
                .map_err(|error| VersionHistoryError::File { file, error })?;

            versions.push((*version, definition));
        }

        versions.sort_by_key(|(version, _)| *version);

        Ok(versions)
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn footer(&self) -> &MajorFooter {
        &self.footer
    }

    pub(crate) fn apply_model(&mut self, model: &D)
    where
        D: VersionedDefinition,
    {
        for version in &mut self.versions {
            version.definition.apply_model(model, version.version);
        }
    }

    /// Gives the renamed items of each major's versions their previous names and the fields each minor adds their
    /// fills, keyed by the version that records the migration.
    pub fn apply_migrations(
        &mut self,
        migrations: &BTreeMap<Version, VersionMigration>,
    ) -> Result<(), VersionHistoryError>
    where
        D: VersionedDefinition,
    {
        let mut versions: Vec<(Version, D)> = std::mem::take(&mut self.versions)
            .into_iter()
            .map(|version| (version.version, version.definition))
            .collect();

        Self::apply_migrations_to(&self.name, &mut versions, migrations)?;
        self.versions = Self::build(Path::new(&self.name), &self.name, versions)?;
        self.migrations = Self::collect_major_migrations(migrations);

        Ok(())
    }

    fn apply_migrations_to(
        name: &str,
        versions: &mut [(Version, D)],
        migrations: &BTreeMap<Version, VersionMigration>,
    ) -> Result<(), VersionHistoryError>
    where
        D: VersionedDefinition,
    {
        for (version, definition) in versions {
            let applicable = migrations.iter().filter(|(migration_version, _)| {
                migration_version.major == version.major && migration_version.minor <= version.minor
            });

            for (migration_version, migration) in applicable {
                let result = if migration_version.minor == 0 {
                    renames::MigrationApplier::new(migration).apply_renames(definition)
                } else {
                    renames::MigrationApplier::new(migration).apply_fills(definition)
                };

                result.map_err(|reason| VersionHistoryError::Migration {
                    name: name.to_owned(),
                    version: *migration_version,
                    reason,
                })?;
            }
        }

        Ok(())
    }

    fn collect_major_migrations(
        migrations: &BTreeMap<Version, VersionMigration>,
    ) -> BTreeMap<u16, VersionMigration> {
        migrations
            .iter()
            .filter(|(version, _)| version.minor == 0)
            .map(|(version, migration)| (version.major, migration.clone()))
            .collect()
    }

    /// How values of the major before `major` convert to and from it.
    #[must_use]
    pub fn find_migration(&self, major: u16) -> Option<&VersionMigration> {
        self.migrations.get(&major)
    }

    #[must_use]
    pub fn versions(&self) -> &[DefinitionVersion<D>] {
        &self.versions
    }

    #[must_use]
    pub fn latest(&self) -> Option<&DefinitionVersion<D>> {
        self.versions.last()
    }

    #[must_use]
    pub fn find_major(&self, major: u16) -> Option<MinorVersionTable<'_, D>> {
        let start = self
            .versions
            .iter()
            .position(|version| version.version.major == major)?;
        let end = self.versions[start..]
            .iter()
            .position(|version| version.version.major != major)
            .map_or(self.versions.len(), |end| start + end);

        Some(MinorVersionTable {
            versions: &self.versions[start..end],
            migration: self.migrations.get(&major),
        })
    }

    fn build_from_data(
        folder: &Path,
        name: &str,
        versions: Vec<(Version, D)>,
        additions: Vec<D::AdditionTable>,
        revisions: Vec<u32>,
    ) -> Result<Vec<DefinitionVersion<D>>, VersionHistoryError> {
        if versions.is_empty() {
            return Err(VersionHistoryError::Folder {
                folder: folder.to_owned(),
                failure: FolderFailure::NoVersions {
                    name: name.to_owned(),
                },
            });
        }

        let mut ordered_versions: Vec<DefinitionVersion<D>> = Vec::with_capacity(versions.len());

        for (((version, definition), additions), encoding_revision) in
            versions.into_iter().zip(additions).zip(revisions)
        {
            let previous = ordered_versions.last().map(|previous| previous.version);
            let expected_version = match previous {
                Some(previous) if previous.major == version.major => {
                    Version::new(version.major, previous.minor + 1)
                }
                _ => Version::new(version.major, 0),
            };

            if version != expected_version {
                return Err(VersionHistoryError::Folder {
                    folder: folder.to_owned(),
                    failure: FolderFailure::VersionOrder {
                        version,
                        next: expected_version,
                    },
                });
            }

            let fingerprint =
                definition.compute_fingerprint_at_revision(&additions, encoding_revision);
            let name_fingerprint = definition.name_fingerprint();

            ordered_versions.push(DefinitionVersion {
                version,
                encoding_revision,
                definition,
                additions,
                fingerprint,
                name_fingerprint,
            });
        }

        Ok(ordered_versions)
    }

    fn build(
        folder: &Path,
        name: &str,
        versions: Vec<(Version, D)>,
    ) -> Result<Vec<DefinitionVersion<D>>, VersionHistoryError> {
        if versions.is_empty() {
            return Err(VersionHistoryError::Folder {
                folder: folder.to_owned(),
                failure: FolderFailure::NoVersions {
                    name: name.to_owned(),
                },
            });
        }

        let mut ordered_versions: Vec<DefinitionVersion<D>> = Vec::with_capacity(versions.len());

        for (version, definition) in versions {
            let previous = ordered_versions.last().map(|previous| previous.version);
            let expected_version = match previous {
                Some(previous) if previous.major == version.major => {
                    Version::new(version.major, previous.minor + 1)
                }
                _ => Version::new(version.major, 0),
            };

            if version != expected_version {
                return Err(VersionHistoryError::Folder {
                    folder: folder.to_owned(),
                    failure: FolderFailure::VersionOrder {
                        version,
                        next: expected_version,
                    },
                });
            }

            let additions = match ordered_versions
                .last()
                .filter(|previous| previous.version.major == version.major)
            {
                None => D::AdditionTable::default(),
                Some(previous) => D::compare(
                    &previous.definition,
                    &previous.additions,
                    &definition,
                    version.minor,
                )
                .map_err(|error| VersionHistoryError::File {
                    file: Self::resolve_file(folder, version),
                    error: DefinitionError::new(
                        error.span,
                        format!(
                            "{}; only a new major version ({}.0) may do that",
                            error.message,
                            version.major + 1
                        ),
                    ),
                })?,
            };
            let encoding_revision = crate::CURRENT_ENCODING_REVISION;
            let fingerprint =
                definition.compute_fingerprint_at_revision(&additions, encoding_revision);
            let name_fingerprint = definition.name_fingerprint();

            ordered_versions.push(DefinitionVersion {
                version,
                encoding_revision,
                definition,
                additions,
                fingerprint,
                name_fingerprint,
            });
        }

        Ok(ordered_versions)
    }

    fn resolve_file(folder: &Path, version: Version) -> PathBuf {
        folder.join(format!("{version}.{}", D::EXTENSION))
    }
}

impl<'v, D: VersionedDefinition> MinorVersionTable<'v, D> {
    /// How values of the previous major convert to and from this one; empty without a migration.
    #[must_use]
    pub fn migration(&self) -> &'v VersionMigration {
        self.migration.unwrap_or(&EMPTY_MIGRATION)
    }

    #[must_use]
    pub fn major(&self) -> u16 {
        self.latest().version.major
    }

    #[must_use]
    pub fn latest(&self) -> &'v DefinitionVersion<D> {
        &self.versions[self.versions.len() - 1]
    }

    #[must_use]
    pub fn versions(&self) -> &'v [DefinitionVersion<D>] {
        self.versions
    }

    #[must_use]
    pub fn find_version(&self, minor: u16) -> Option<&'v DefinitionVersion<D>> {
        self.versions.get(usize::from(minor))
    }
}

impl VersionedDefinition for crate::model::Schema {
    type AdditionTable = AdditionTable;

    const EXTENSION: &'static str = "schema";

    fn parse(source: &str, library: &mut SchemaLibrary) -> Result<Self, DefinitionError> {
        Self::parse_in(source, library)
    }

    fn read_entries(
        _version: Version,
        entries: &[crate::commit::Entry],
        footer: &MajorFooter,
        _status_footer: &MajorFooter,
        library: &mut SchemaLibrary,
    ) -> Result<Self, HistoryFileError> {
        crate::commit::SchemaEntryReader::new(entries, footer).read(library)
    }

    fn add_entries(
        definition: &Self,
        additions: &mut Self::AdditionTable,
        entries: &[crate::commit::Entry],
        minor: u16,
    ) -> Result<(), HistoryFileError> {
        SchemaAdditionRecorder::new(definition).add_entries(additions, entries, minor)
    }

    fn add_imports(
        definition: &Self,
        previous: Option<&Self::AdditionTable>,
        additions: &mut Self::AdditionTable,
        minor: u16,
    ) {
        SchemaAdditionRecorder::new(definition).add_imports(previous, additions, minor);
    }

    fn compare(
        older: &Self,
        old_additions: &AdditionTable,
        newer: &Self,
        minor: u16,
    ) -> Result<AdditionTable, DefinitionError> {
        let mut comparison = TypeComparison::new(older, old_additions, newer, minor);

        comparison.compare_imports()?;
        comparison.compare_by_name(true)?;

        Ok(comparison.into_additions())
    }

    fn compute_fingerprint(&self, additions: &AdditionTable) -> u32 {
        TypeFingerprint::hash_schema(self, additions)
    }

    fn compute_fingerprint_at_revision(
        &self,
        additions: &AdditionTable,
        encoding_revision: u32,
    ) -> u32 {
        TypeFingerprint::hash_schema_at_revision(self, additions, encoding_revision)
    }

    fn name_fingerprint(&self) -> u32 {
        NameFingerprint::hash_schema(self)
    }

    fn set_previous_name(&mut self, rename: &Rename) -> Result<(), String> {
        Schema::set_previous_name(self, rename)
    }

    fn find_schema(definition: &Self) -> &Schema {
        definition
    }

    fn find_field_mut(&mut self, path: &str) -> Option<&mut Field> {
        Schema::find_field_mut(self, path)
    }

    fn find_imports(definition: &Self) -> &[Import] {
        definition.imports()
    }
}
