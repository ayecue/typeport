use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use typedef_schema::{
    CommitAction, DefinitionHistory, EntryKind, FillSource, HistoryFolder, MajorData, MajorFooter,
    MigrationResponseTable, Schema, SchemaLibrary, SurveyError, Version, VersionedDefinition,
};

use crate::{CommandError, Confirmation, FolderOperation};

/// Defers history writes, in dependency order, until every requested folder is validated.
#[derive(Default)]
pub struct LockPlan<'a> {
    folders: HashSet<PathBuf>,
    writes: Vec<Box<dyn FnOnce() -> Result<(), CommandError> + 'a>>,
}

impl LockPlan<'_> {
    pub fn apply(self) -> Result<(), CommandError> {
        for write in self.writes {
            write()?;
        }

        Ok(())
    }
}

pub struct HistoryRunner<'l, D: VersionedDefinition> {
    library: &'l mut SchemaLibrary,
    definition: PhantomData<D>,
}

impl<'l, D: VersionedDefinition> HistoryRunner<'l, D> {
    #[must_use]
    pub fn new(library: &'l mut SchemaLibrary) -> Self {
        Self {
            library,
            definition: PhantomData,
        }
    }

    pub fn run(&mut self, operation: FolderOperation, folder: &Path) -> Result<(), CommandError> {
        match operation {
            FolderOperation::Status => self.print_status(folder),
            FolderOperation::Commit {
                confirmation,
                responses,
            } => self.commit(folder, confirmation, responses.into_responses()),
            FolderOperation::Lock { with_imports } => self.lock(folder, with_imports),
            FolderOperation::Check => self.check(folder),
            FolderOperation::Show => Self::print_records(folder),
            FolderOperation::Diff { from, to } => self.print_difference(folder, from, to),
        }
    }

    pub fn print_status(&mut self, folder: &Path) -> Result<(), CommandError> {
        let history = DefinitionHistory::<D>::load(folder, self.library)?;
        let release = history
            .history()
            .newest_release()
            .map_or_else(|| "none".to_owned(), |file| file.version.to_string());
        let state = match (history.draft(), history.plan_commit()) {
            (_, CommitAction::NoChange) => "the history records the model".to_owned(),
            (Some(draft), _) => format!("{}; commit to record it", history.describe_draft(draft)),
            (None, _) => {
                "the model describes the newest locked version; commit to remove the open version"
                    .to_owned()
            }
        };
        let open_suffix = history
            .history()
            .open()
            .map(|file| format!(", open {}", file.version))
            .unwrap_or_default();

        println!(
            "{}: locked {release}{open_suffix}: {state}",
            folder.display()
        );

        Ok(())
    }

    pub fn commit(
        &mut self,
        folder: &Path,
        confirmation: Confirmation,
        mut responses: MigrationResponseTable,
    ) -> Result<(), CommandError> {
        let mut history = DefinitionHistory::<D>::load(folder, self.library)?;

        loop {
            let questions = history.find_questions(&responses);

            if questions.is_empty() {
                break;
            }

            if !confirmation.is_interactive() {
                return Err(CommandError::new(format!(
                    "{}: {}Pass the responses with `--responses <file>`.",
                    folder.display(),
                    SurveyError::OpenQuestions(questions)
                )));
            }

            for question in questions {
                let response = confirmation.query(&question)?;

                responses.insert(question.section, question.key, response);
            }
        }

        let action = history
            .plan_commit_with(&responses)
            .map_err(|error| CommandError::new(error.to_string()))?;

        if action.creates_version() {
            let description = history
                .describe_resolved_draft(&responses)
                .map_err(|error| CommandError::new(error.to_string()))?;
            let (CommitAction::Create(version) | CommitAction::Replace { version, .. }) = action
            else {
                unreachable!("the action creates a version");
            };
            let question = format!("{}: {description}. Create {version}?", folder.display());

            if !confirmation.confirm(&question)? {
                return Err(CommandError::new(format!(
                    "{}: no version created",
                    folder.display()
                )));
            }
        }

        let message = match history.commit(&responses)? {
            CommitAction::NoChange => "the history records the model".to_owned(),
            CommitAction::RemoveOpen(version) => format!("removed the open version {version}"),
            CommitAction::Update(version) => format!("updated the open version {version}"),
            CommitAction::Create(version) => format!("created {version}"),
            CommitAction::Replace { open, version } => {
                format!("replaced the open version {open} with {version}")
            }
        };

        println!("{}: {message}", folder.display());

        Ok(())
    }

    /// Without `with_imports`, fails when the open version imports an open schema version.
    pub fn lock(&mut self, folder: &Path, with_imports: bool) -> Result<(), CommandError> {
        let mut plan = LockPlan::default();

        self.plan_lock(folder, with_imports, &mut plan)?;

        plan.apply()
    }

    pub fn plan_lock<'a>(
        &mut self,
        folder: &Path,
        with_imports: bool,
        plan: &mut LockPlan<'a>,
    ) -> Result<(), CommandError>
    where
        D: 'a,
    {
        let history = DefinitionHistory::<D>::load(folder, self.library)?;

        self.plan_history(history, with_imports, plan)
    }

    fn plan_history<'a>(
        &mut self,
        mut history: DefinitionHistory<D>,
        with_imports: bool,
        plan: &mut LockPlan<'a>,
    ) -> Result<(), CommandError>
    where
        D: 'a,
    {
        let folder = history.history().folder();
        let open = history.check_lock()?;
        let path = folder
            .canonicalize()
            .map_err(|error| CommandError::new(format!("{}: {error}", folder.display())))?;

        if !plan.folders.insert(path) {
            return Ok(());
        }

        let pins = Self::find_pins(history.history(), open);

        for (name, version) in pins {
            let Some(import_folder) = self.library.find_folder(&name) else {
                continue;
            };
            let import = DefinitionHistory::<Schema>::load(&import_folder, self.library)?;

            if import
                .history()
                .open()
                .is_none_or(|open| open.version != version)
            {
                continue;
            }

            if !with_imports
                && !import_folder
                    .canonicalize()
                    .is_ok_and(|path| plan.folders.contains(&path))
            {
                return Err(CommandError::new(format!(
                    "{}: {} pins `{name}` {version}, which is open; lock it first, or pass `--with-imports`",
                    folder.display(),
                    open
                )));
            }

            HistoryRunner::<Schema>::new(self.library).plan_history(import, true, plan)?;
        }

        plan.writes.push(Box::new(move || {
            let version = history.lock()?;

            println!("{}: locked {version}", history.history().folder().display());

            Ok(())
        }));

        Ok(())
    }

    pub fn check(&mut self, folder: &Path) -> Result<(), CommandError> {
        let history = DefinitionHistory::<D>::load(folder, self.library)?;

        history.resolve_versions(self.library)?;

        if history.footer_is_stale() {
            return Err(CommandError::new(format!(
                "{}: the footer is stale; run `typeport commit {}` to refresh it",
                folder.display(),
                folder.display()
            )));
        }

        if history.plan_commit() != CommitAction::NoChange {
            return Err(CommandError::new(format!(
                "{}: the model has changes the history doesn't record; run `typeport commit {}`",
                folder.display(),
                folder.display()
            )));
        }

        history.history().check_notes::<D>()?;

        Ok(())
    }

    pub fn print_records(file: &Path) -> Result<(), CommandError> {
        let bytes = std::fs::read(file)
            .map_err(|error| CommandError::new(format!("{}: {error}", file.display())))?;

        let data = MajorData::parse(file, &bytes)?;

        for record in data.files {
            let state = record.lock.map_or_else(
                || "open".to_owned(),
                |lock| format!("locked {:08x}", lock.hash),
            );

            println!(
                "# {} {}, {state}, encoding {}",
                record.version,
                record.form().describe(),
                record.encoding_revision
            );
            print!("{}", record.format_entries());

            if let Some(migration) = &record.migration {
                println!("# {} migration", record.version);
                print!("{}", migration.format_rules(D::describe_kind));
            }
        }

        Self::print_footer(&data.footer)?;

        Ok(())
    }

    fn print_footer(footer: &MajorFooter) -> Result<(), CommandError> {
        println!("# footer");

        for declaration in &footer.ordinary_tag_declarations {
            for line in &declaration.docs {
                println!("/// {line}");
            }

            let ty = declaration
                .ty
                .as_ref()
                .map_or_else(String::new, |ty| format!(": {ty:?}"));
            let places = declaration.places.join(", ");
            let repeatable = if declaration.repeatable {
                " repeated"
            } else {
                ""
            };

            println!("tag {}{ty} on {places}{repeatable}", declaration.name);
        }

        for item in &footer.items {
            if item.docs.is_empty() && item.ordinary_tags.is_empty() {
                continue;
            }

            println!("{}:", item.path);
            for line in &item.docs {
                println!("  /// {line}");
            }

            for tag in &item.ordinary_tags {
                let value = tag.value.as_ref().map_or_else(String::new, |value| {
                    format!("({})", FillSource::write_literal(value))
                });

                println!("  @{}{value}", tag.name);
            }
        }

        for line in D::show_footer_extension(&footer.extension)? {
            println!("{line}");
        }

        Ok(())
    }

    pub fn print_difference(
        &mut self,
        folder: &Path,
        from: Version,
        to: Version,
    ) -> Result<(), CommandError> {
        let replay = HistoryFolder::load(folder)?.replay(D::is_setting);
        let find = |version: Version| {
            replay
                .iter()
                .find(|replay| replay.version == version)
                .map(|replay| {
                    replay
                        .entries
                        .iter()
                        .map(|entry| entry.to_json().to_string())
                        .collect::<Vec<_>>()
                })
                .ok_or_else(|| {
                    CommandError::new(format!(
                        "{}: the history has no version {version}",
                        folder.display()
                    ))
                })
        };
        let (from_entries, to_entries) = (find(from)?, find(to)?);
        let mut counts: HashMap<&str, i32> = HashMap::new();

        for entry in &from_entries {
            *counts.entry(entry).or_default() -= 1;
        }

        for entry in &to_entries {
            *counts.entry(entry).or_default() += 1;
        }

        for entry in &from_entries {
            if counts.get(entry.as_str()).is_some_and(|count| *count < 0) {
                println!("- {entry}");
            }
        }

        for entry in &to_entries {
            if counts.get(entry.as_str()).is_some_and(|count| *count > 0) {
                println!("+ {entry}");
            }
        }

        Ok(())
    }

    fn find_pins(history: &HistoryFolder, version: Version) -> Vec<(String, Version)> {
        history
            .replay(D::is_setting)
            .into_iter()
            .find(|replay| replay.version == version)
            .map(|replay| {
                replay
                    .entries
                    .iter()
                    .filter(|entry| entry.kind == EntryKind::IMPORT)
                    .filter_map(|entry| {
                        let number = |index: usize| {
                            entry
                                .attribute(index)
                                .as_u64()
                                .and_then(|number| u16::try_from(number).ok())
                        };

                        Some((entry.path.clone(), Version::new(number(0)?, number(1)?)))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}
