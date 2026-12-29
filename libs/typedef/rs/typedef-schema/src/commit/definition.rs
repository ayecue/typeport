use std::path::{Path, PathBuf};

use super::{
    HISTORY_FOLDER, HistoryError, HistoryFileError, HistoryFolder, MODEL_NAME, MajorFooter,
    VersionClassification, VersionDraft, VersionRecord,
};
use crate::library::SchemaLibrary;
use crate::migration::{
    FillResolution, MigrationQuestion, MigrationResponseTable, MigrationSurvey, SurveyError,
    VersionMigration,
};
use crate::versions::{Version, VersionHistory, VersionedDefinition};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitAction {
    NoChange,
    RemoveOpen(Version),
    Update(Version),
    Create(Version),
    Replace { open: Version, version: Version },
}

impl CommitAction {
    /// A user confirms a created version first.
    #[must_use]
    pub fn creates_version(self) -> bool {
        matches!(self, Self::Create(_) | Self::Replace { .. })
    }
}

#[derive(Debug)]
pub struct DefinitionHistory<D: VersionedDefinition> {
    name: String,
    history: HistoryFolder,
    model_file: PathBuf,
    model_hash: u32,
    release_definition: Option<D>,
    draft: Option<VersionDraft>,
    model: D,
}

impl<D: VersionedDefinition> DefinitionHistory<D> {
    pub fn load(folder: &Path, library: &mut SchemaLibrary) -> Result<Self, HistoryError> {
        let name = folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let history = HistoryFolder::load(folder)?;
        let model_file = folder.join(format!("{MODEL_NAME}.{}", D::EXTENSION));
        let model_bytes = std::fs::read(&model_file).map_err(|source| HistoryFileError::Read {
            file: model_file.clone(),
            source,
        })?;
        let model_source =
            String::from_utf8(model_bytes).map_err(|source| HistoryFileError::Read {
                file: model_file.clone(),
                source: std::io::Error::new(std::io::ErrorKind::InvalidData, source),
            })?;

        Self::from_model_source(name, history, model_file, &model_source, library)
    }

    pub fn from_model_source(
        name: String,
        mut history: HistoryFolder,
        model_file: PathBuf,
        model_source: &str,
        library: &mut SchemaLibrary,
    ) -> Result<Self, HistoryError> {
        let model =
            D::parse(model_source, library).map_err(|source| HistoryError::ModelDefinition {
                model: model_file.clone(),
                source,
            })?;
        let mut replay = history.replay(D::is_setting);
        let model_hash = MajorFooter::hash_model_source(model_source.as_bytes());

        for version in &mut replay {
            D::normalize_entries(&mut version.entries);
        }

        if let Some(open) = history.open_mut()
            && let Some(full) = replay
                .iter()
                .find(|version| version.version == open.version)
        {
            D::normalize_patch_entries(&mut open.entries, &full.entries);
        }

        let model_entries = model.to_entries();
        let mut release_definition = None;
        let draft = match replay.iter().rev().find(|version| version.lock.is_some()) {
            Some(release) => {
                let version_numbers: Vec<_> =
                    history.files().iter().map(|file| file.version).collect();
                let mut model_footer = model.to_footer();

                model.complete_footer(&mut model_footer, &version_numbers);

                let versions = VersionHistory::<D>::from_history_parts_in(
                    &name,
                    &history,
                    Some(&model_footer),
                    false,
                    library,
                )?;

                let latest = versions.latest().expect("a release");

                release_definition = Some(latest.definition.clone());

                if release.encoding_revision == crate::CURRENT_ENCODING_REVISION {
                    VersionClassification::new(
                        (
                            &release.entries,
                            &latest.definition,
                            &latest.additions,
                            release.version,
                        ),
                        (&model_entries, &model),
                    )
                    .resolve()
                } else {
                    Some(VersionDraft {
                        version: Version::new(release.version.major + 1, 0),
                        entries: model_entries,
                        reason: Some(format!(
                            "uses encoding revision {} instead of {}",
                            crate::CURRENT_ENCODING_REVISION,
                            release.encoding_revision
                        )),
                        fills: Vec::new(),
                        major: None,
                    })
                }
            }
            None => Some(VersionDraft {
                version: history
                    .open()
                    .map_or(Version::new(1, 0), |open| open.version),
                entries: model_entries,
                reason: None,
                fills: Vec::new(),
                major: None,
            }),
        };

        Ok(Self {
            name,
            history,
            model_file,
            model_hash,
            release_definition,
            draft,
            model,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn history(&self) -> &HistoryFolder {
        &self.history
    }

    #[must_use]
    pub fn model(&self) -> &D {
        &self.model
    }

    #[must_use]
    pub fn footer_is_stale(&self) -> bool {
        self.history.newest().is_some_and(|newest| {
            self.history.footer(newest.version.major) != Some(&self.create_footer())
        })
    }

    fn create_footer(&self) -> typedef_schema_history::MajorFooter {
        let mut footer = self.model.to_footer();
        let versions: Vec<_> = self
            .history
            .files()
            .iter()
            .map(|file| file.version)
            .collect();

        self.model.complete_footer(&mut footer, &versions);
        footer.model_hash = self.model_hash;

        footer
    }

    fn refresh_footer(&mut self) -> Result<(), HistoryError> {
        let Some(newest) = self.history.newest() else {
            return Ok(());
        };
        let major = newest.version.major;
        let footer = self.create_footer();

        if self.history.footer(major) != Some(&footer) {
            self.history.write_footer(major, footer)?;
        }

        Ok(())
    }

    #[must_use]
    pub fn model_file(&self) -> &Path {
        &self.model_file
    }

    #[must_use]
    pub fn draft(&self) -> Option<&VersionDraft> {
        self.draft.as_ref()
    }

    #[must_use]
    pub fn current_version(&self) -> Option<Version> {
        self.draft
            .as_ref()
            .map(|draft| draft.version)
            .or_else(|| self.history.newest_release().map(|file| file.version))
    }

    /// The newest version uses the model's footer, so that it has the current docs, tags and statuses.
    pub fn resolve_versions(
        &self,
        library: &mut SchemaLibrary,
    ) -> Result<VersionHistory<D>, HistoryError> {
        if let Some(draft) = &self.draft {
            let open = self.history.open().map(|open| open.version);

            if open != Some(draft.version) {
                return Err(HistoryError::ModelChange {
                    model: self.model_file.clone(),
                    description: self.describe_draft(draft),
                });
            }
        }

        let footer = self.create_footer();
        let mut versions = VersionHistory::from_history_parts_in(
            &self.name,
            &self.history,
            Some(&footer),
            self.draft.is_some(),
            library,
        )?;

        versions.apply_model(&self.model);

        Ok(versions)
    }

    #[must_use]
    pub fn plan_commit(&self) -> CommitAction {
        Self::plan_draft(self.draft.as_ref(), self.history.open())
    }

    pub fn plan_commit_with(
        &self,
        responses: &MigrationResponseTable,
    ) -> Result<CommitAction, SurveyError> {
        let (draft, _) = self.resolve_draft(responses)?;

        Ok(Self::plan_draft(draft.as_ref(), self.history.open()))
    }

    fn plan_draft(draft: Option<&VersionDraft>, open: Option<&VersionRecord>) -> CommitAction {
        match (draft, open) {
            (None, None) => CommitAction::NoChange,
            (None, Some(open)) => CommitAction::RemoveOpen(open.version),
            (Some(draft), None) => CommitAction::Create(draft.version),
            (Some(draft), Some(open)) if open.version == draft.version => {
                if open.entries == draft.entries {
                    CommitAction::NoChange
                } else {
                    CommitAction::Update(draft.version)
                }
            }
            (Some(draft), Some(open)) => CommitAction::Replace {
                open: open.version,
                version: draft.version,
            },
        }
    }

    /// The questions of a draft without a response; the responses to them may raise further questions.
    #[must_use]
    pub fn find_questions(&self, responses: &MigrationResponseTable) -> Vec<MigrationQuestion> {
        match self.resolve_draft(responses) {
            Err(SurveyError::OpenQuestions(questions)) => questions,
            _ => Vec::new(),
        }
    }

    /// `None` unless the draft records a migration.
    pub fn resolve_migration(
        &self,
        responses: &MigrationResponseTable,
    ) -> Result<Option<VersionMigration>, SurveyError> {
        self.resolve_draft(responses)
            .map(|(_, migration)| migration)
    }

    fn resolve_draft(
        &self,
        responses: &MigrationResponseTable,
    ) -> Result<(Option<VersionDraft>, Option<VersionMigration>), SurveyError> {
        let Some(draft) = &self.draft else {
            return Ok((None, None));
        };

        if !draft.fills.is_empty() {
            let release = self
                .release_definition
                .as_ref()
                .expect("a minor has a release");

            return match MigrationSurvey::new(release, &self.model, responses)
                .resolve_fills(&draft.fills)?
            {
                FillResolution::Minor(migration) => Ok((Some(draft.clone()), Some(migration))),
                FillResolution::Major => {
                    let major = draft
                        .major
                        .as_deref()
                        .expect("a fill draft has a major")
                        .clone();
                    let migration =
                        MigrationSurvey::new(release, &self.model, responses).resolve()?;

                    Ok((Some(major), Some(migration)))
                }
            };
        }

        let migration = if draft.version.minor == 0 {
            self.release_definition
                .as_ref()
                .map(|release| MigrationSurvey::new(release, &self.model, responses).resolve())
                .transpose()?
        } else {
            None
        };

        Ok((Some(draft.clone()), migration))
    }

    pub fn commit(
        &mut self,
        responses: &MigrationResponseTable,
    ) -> Result<CommitAction, HistoryError> {
        let (draft, migration) =
            self.resolve_draft(responses)
                .map_err(|source| HistoryError::Migration {
                    model: self.model_file.clone(),
                    source: Box::new(source),
                })?;
        let action = Self::plan_draft(draft.as_ref(), self.history.open());
        let migration = if action.creates_version() || matches!(action, CommitAction::Update(_)) {
            migration
        } else {
            None
        };

        match action {
            CommitAction::NoChange => {}
            CommitAction::RemoveOpen(_) => self.history.remove_open()?,
            CommitAction::Update(_) | CommitAction::Create(_) | CommitAction::Replace { .. } => {
                if matches!(action, CommitAction::Replace { .. }) {
                    self.history.remove_open()?;
                }

                let draft = draft.as_ref().expect("a draft version");
                let mut record =
                    VersionRecord::new(draft.version, draft.entries.clone(), migration);

                if draft.version.minor > 0
                    && let Some(release) = self.history.newest_release()
                    && release.version.major == draft.version.major
                {
                    record.encoding_revision = release.encoding_revision;
                }

                self.history.write_file(record)?;
            }
        }

        self.refresh_footer()?;
        self.history.write_notes::<D>()?;

        Ok(action)
    }

    pub fn check_lock(&self) -> Result<Version, HistoryError> {
        let Some(open) = self.history.open() else {
            return Err(HistoryError::Model {
                model: self.model_file.clone(),
                reason: "no open version to lock".to_owned(),
            });
        };

        if self.plan_commit() != CommitAction::NoChange {
            return Err(HistoryError::ModelChange {
                model: self.model_file.clone(),
                description: format!(
                    "the model has changes the open version {} doesn't record",
                    open.version
                ),
            });
        }

        Ok(open.version)
    }

    pub fn lock(&mut self) -> Result<Version, HistoryError> {
        let version = self.check_lock()?;
        let mut file = self.history.open().expect("checked open version").clone();
        let previous = self.history.find_previous_hash(file.version);

        file.lock(previous);
        self.history.write_file(file)?;
        self.refresh_footer()?;
        self.history.write_notes::<D>()?;

        Ok(version)
    }

    #[must_use]
    pub fn history_path(&self) -> PathBuf {
        self.history.folder().join(HISTORY_FOLDER)
    }

    pub fn describe_resolved_draft(
        &self,
        responses: &MigrationResponseTable,
    ) -> Result<String, SurveyError> {
        let (draft, _) = self.resolve_draft(responses)?;

        Ok(self.describe_draft(draft.as_ref().expect("a draft version")))
    }

    #[must_use]
    pub fn describe_draft(&self, draft: &VersionDraft) -> String {
        let kind = if draft.version.minor == 0 {
            "major"
        } else {
            "minor"
        };

        let fill_description = if draft.fills.is_empty() {
            String::new()
        } else {
            format!(" with fills for {}", draft.fills.join(", "))
        };

        match &draft.reason {
            Some(reason) => format!(
                "the model describes the new {kind} {}: {reason}",
                draft.version
            ),
            None => format!(
                "the model describes the new {kind} {}{fill_description}",
                draft.version
            ),
        }
    }
}
