use std::collections::HashMap;
use std::path::{Path, PathBuf};

use typedef_schema_definition::{ImportResolver, ImportedSchema};

use crate::commit::{HistoryError, HistoryFileError, HistoryFolder, MODEL_NAME, MajorFooter};
use crate::error::DefinitionError;
use crate::model::{Import, ImportRequirement, Schema};
use crate::names::Name;
use crate::versions::{
    DefinitionVersion, Version, VersionHistory, VersionHistoryError, VersionedDefinition,
};

/// Resolves imports in the folder `name` of the first root that has one, loading each folder once.
#[derive(Debug, Default)]
pub struct SchemaLibrary {
    roots: Vec<PathBuf>,
    histories: HashMap<PathBuf, VersionHistory<Schema>>,
    resolution_stack: Vec<PathBuf>,
}

impl SchemaLibrary {
    #[must_use]
    pub fn new(roots: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            roots: roots.into_iter().collect(),
            ..Self::default()
        }
    }

    pub fn load<D: VersionedDefinition>(
        &mut self,
        folder: &Path,
    ) -> Result<VersionHistory<D>, HistoryError> {
        let name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| HistoryFileError::Folder {
                folder: folder.to_owned(),
                reason: "the schema folder has no UTF-8 name".to_owned(),
            })?;
        let history = HistoryFolder::load(folder)?;
        let versions = VersionHistory::from_history_in(name, &history, self)?;

        Self::verify_model(folder, D::EXTENSION, versions.footer().model_hash)?;

        Ok(versions)
    }

    fn verify_model(
        folder: &Path,
        extension: &str,
        committed_hash: u32,
    ) -> Result<(), HistoryFileError> {
        let model = folder.join(format!("{MODEL_NAME}.{extension}"));
        let source = std::fs::read(&model).map_err(|source| HistoryFileError::Read {
            file: model,
            source,
        })?;

        if committed_hash != 0 && MajorFooter::hash_model_source(&source) != committed_hash {
            return Err(HistoryFileError::Folder {
                folder: folder.to_owned(),
                reason: format!(
                    "the model source changed without commit; run `typeport commit {}`",
                    folder.display()
                ),
            });
        }

        Ok(())
    }

    pub fn build_versions<D: VersionedDefinition>(
        &mut self,
        name: &str,
        sources: &[(Version, &str)],
    ) -> Result<VersionHistory<D>, VersionHistoryError> {
        VersionHistory::from_sources_in(name, sources, self)
    }

    /// `use source_map;` reads the folder `source-map`.
    fn resolve_version(
        &mut self,
        import: &Import,
    ) -> Result<DefinitionVersion<Schema>, DefinitionError> {
        let error = |message: String| DefinitionError::new(import.span(), message);
        let Some(folder) = self.find_folder(&import.name) else {
            return Err(error(format!(
                "no schema folder `{}` in {}",
                Name::from_snake(&import.name).to_kebab(),
                self.describe_roots()
            )));
        };

        if !self.histories.contains_key(&folder) {
            if self.resolution_stack.contains(&folder) {
                return Err(error(format!(
                    "`{}` is part of a circular import",
                    import.name
                )));
            }

            self.resolution_stack.push(folder.clone());

            let history = self.load::<Schema>(&folder);

            self.resolution_stack.pop();
            self.histories.insert(
                folder.clone(),
                history
                    .map_err(|cause| error(format!("can't import `{}`: {cause}", import.name)))?,
            );
        }

        let versions = self.histories[&folder].versions();

        versions
            .iter()
            .rev()
            .find(|version| import.requirement.accepts(version.version))
            .cloned()
            .ok_or_else(|| {
                let requirement = match import.requirement {
                    ImportRequirement::Newest => "a version".to_owned(),
                    ImportRequirement::Major(major) => format!("a version {major}.x"),
                    ImportRequirement::Exact(version) => format!("version {version}"),
                };

                error(format!("`{}` has no {requirement}", import.name))
            })
    }

    /// Skips folders without a `model.schema`, such as a protocol folder of the same name.
    #[must_use]
    pub fn find_folder(&self, name: &str) -> Option<PathBuf> {
        let folder_name = Name::from_snake(name).to_kebab();
        let model_name = format!("{MODEL_NAME}.{}", Schema::EXTENSION);

        self.roots
            .iter()
            .map(|root| root.join(&folder_name))
            .find(|folder| folder.join(&model_name).is_file())
    }

    pub fn folders(&self) -> impl Iterator<Item = &Path> {
        self.histories.keys().map(PathBuf::as_path)
    }

    fn describe_roots(&self) -> String {
        if self.roots.is_empty() {
            return "an empty schema library".to_owned();
        }

        let roots: Vec<String> = self
            .roots
            .iter()
            .map(|root| format!("`{}`", root.display()))
            .collect();

        roots.join(", ")
    }
}

impl ImportResolver for SchemaLibrary {
    fn resolve(&mut self, import: &Import) -> Result<ImportedSchema, DefinitionError> {
        self.resolve_version(import).map(|version| ImportedSchema {
            version: version.version,
            schema: version.definition,
            additions: version.additions,
        })
    }
}
