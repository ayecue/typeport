use std::collections::BTreeMap;
use std::path::Path;

use typedef_schema::{
    CommitAction, DefinitionHistory, MODEL_NAME, MigrationResponseTable, ResponseSection,
    SchemaLibrary, Version, VersionedDefinition,
};

pub struct HistoryRecorder<'l> {
    library: &'l mut SchemaLibrary,
    responses: BTreeMap<Version, MigrationResponseTable>,
    is_manual_by_default: bool,
}

impl<'l> HistoryRecorder<'l> {
    #[must_use]
    pub fn new(library: &'l mut SchemaLibrary) -> Self {
        Self {
            library,
            responses: BTreeMap::new(),
            is_manual_by_default: false,
        }
    }

    /// Questions without a response get `none` for renames and `manual` otherwise.
    #[must_use]
    pub fn with_manual_migrations(mut self) -> Self {
        self.is_manual_by_default = true;

        self
    }

    /// Replaces the response table for this version only.
    #[must_use]
    pub fn with_responses(mut self, version: &str, responses: MigrationResponseTable) -> Self {
        self.responses
            .insert(version.parse().expect("a version such as `2.0`"), responses);

        self
    }

    /// Creates the folder and commits each model. An empty slice creates no history.
    pub fn record<D: VersionedDefinition>(&mut self, folder: &Path, models: &[(&str, &str)]) {
        std::fs::create_dir_all(folder).expect("the definition folder to be created");

        for (index, (version, model)) in models.iter().enumerate() {
            let version: Version = version.parse().expect("a version such as `1.0`");

            std::fs::write(folder.join(format!("{MODEL_NAME}.{}", D::EXTENSION)), model)
                .expect("the model to be written");

            let mut history =
                DefinitionHistory::<D>::load(folder, self.library).expect("the model to load");

            let mut responses = self.responses.get(&version).cloned().unwrap_or_default();
            let mut questions = history.find_questions(&responses);

            while self.is_manual_by_default && !questions.is_empty() {
                for question in questions {
                    let response = if question.section == ResponseSection::Rename {
                        "none"
                    } else {
                        "manual"
                    };

                    responses.insert(question.section, question.key, response);
                }

                questions = history.find_questions(&responses);
            }

            assert!(
                questions.is_empty(),
                "{} {version}: open migration questions: {questions:#?}",
                folder.display()
            );
            assert_eq!(
                history.commit(&responses).expect("the model to commit"),
                CommitAction::Create(version),
                "{}",
                folder.display()
            );
            if index + 1 < models.len() {
                history.lock().expect("the version to lock");
            }
        }
    }
}
