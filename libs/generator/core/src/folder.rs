use std::path::Path;

use duplex_protocol::Definition;
use typedef_schema::{
    MODEL_NAME, Schema, SchemaLibrary, TypeMigration, VersionHistory, VersionedDefinition,
};

use crate::{
    DefinitionGenerator, FolderName, GenerationError, ModuleName, OutputFile,
    ProtocolMigrationModule, ProtocolModule, SchemaMigrationModule, SchemaModule, Support, Target,
};

pub trait FolderGenerator: Send + Sync {
    fn name(&self) -> &'static str;

    fn describe_support(&self) -> Support;

    /// Returned paths include the target's output folder.
    fn generate(&self, target: &Target) -> Result<Vec<OutputFile>, GenerationError>;
}

pub struct LanguageFolderGenerator<G> {
    generator: G,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FolderKind {
    Schema,
    Protocol,
}

impl<G: DefinitionGenerator> LanguageFolderGenerator<G> {
    #[must_use]
    pub fn new(generator: G) -> Self {
        Self { generator }
    }

    fn parse_options(&self, target: &Target) -> Result<G::Options, GenerationError> {
        toml::Value::Table(target.options.clone())
            .try_into()
            .map_err(|error: toml::de::Error| {
                GenerationError::Definition(format!(
                    "the options of the `{}` target: {}",
                    self.generator.name(),
                    error.message()
                ))
            })
    }

    fn verify(&self, target: &Target) -> Result<(), GenerationError> {
        let support = self.generator.describe_support();
        let reject =
            |reason: String| GenerationError::reject_by_language(self.generator.name(), reason);

        if let Some(codec) = target
            .codecs
            .iter()
            .find(|codec| !support.codecs.contains(codec))
        {
            return Err(reject(format!(
                "has no `{codec}` codec; its codecs are {}",
                Self::describe_list(support.codecs.iter().copied())
            )));
        }

        if let Some(role) = target.role.filter(|role| !support.roles.contains(role)) {
            return Err(reject(format!(
                "doesn't write the `{}` role; its roles are {}",
                role.keyword(),
                Self::describe_list(support.roles.iter().map(|role| role.keyword()))
            )));
        }

        if target.migrations && !support.migrations {
            return Err(reject("has no migrations".to_owned()));
        }

        Ok(())
    }

    fn describe_list<'n>(names: impl Iterator<Item = &'n str>) -> String {
        let names: Vec<String> = names.map(|name| format!("`{name}`")).collect();

        if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(", ")
        }
    }

    fn find_kind(folder: &Path) -> Result<FolderKind, GenerationError> {
        if folder
            .join(format!("{MODEL_NAME}.{}", Definition::EXTENSION))
            .is_file()
        {
            Ok(FolderKind::Protocol)
        } else if folder
            .join(format!("{MODEL_NAME}.{}", Schema::EXTENSION))
            .is_file()
        {
            Ok(FolderKind::Schema)
        } else {
            Err(GenerationError::reject_folder(
                folder,
                "no `model.schema` or `model.protocol`",
            ))
        }
    }

    fn load<D: VersionedDefinition>(
        target: &Target,
        folder: &Path,
    ) -> Result<VersionHistory<D>, GenerationError> {
        let roots = if target.roots.is_empty() {
            folder.parent().map(Path::to_owned).into_iter().collect()
        } else {
            target.roots.clone()
        };

        SchemaLibrary::new(roots)
            .load::<D>(folder)
            .map_err(|error| GenerationError::reject_folder(folder, error))
    }

    fn select_major<D: VersionedDefinition>(
        target: &Target,
        folder: &Path,
        history: &VersionHistory<D>,
    ) -> Result<u16, GenerationError> {
        let latest = history.latest().ok_or_else(|| {
            GenerationError::reject_folder(folder, "the history records no version")
        })?;
        let major = target.major.unwrap_or(latest.version.major);

        if history.find_major(major).is_none() {
            return Err(GenerationError::reject_folder(
                folder,
                format!("the history has no versions of {major}.x"),
            ));
        }

        Ok(major)
    }

    /// `ruler 1.2 and 2.0`: the newest versions of `older_major` and the major after it.
    fn describe_migration<D: VersionedDefinition>(
        history: &VersionHistory<D>,
        name: &FolderName,
        older_major: u16,
    ) -> String {
        let [older, newer] = [older_major, older_major + 1].map(|major| {
            history
                .find_major(major)
                .map(|versions| versions.latest().version.to_string())
                .unwrap_or_default()
        });

        format!("{} {older} and {newer}", name.as_str())
    }

    fn create_module_name(name: &FolderName, major: u16, target_major: u16) -> ModuleName {
        ModuleName {
            name: name.clone(),
            major: (major != target_major).then_some(major),
        }
    }

    fn generate_schema_folder(
        &self,
        target: &Target,
        folder: &Path,
        options: &G::Options,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let history = Self::load::<Schema>(target, folder)?;
        let name = FolderName::from_folder(folder)?;
        let major = Self::select_major(target, folder, &history)?;
        let create_module = |module_major: u16| {
            let version = history
                .find_major(module_major)
                .map(|versions| versions.latest())?;

            Some(
                SchemaModule::new(
                    Self::create_module_name(&name, module_major, major),
                    &version.definition,
                    &version.additions,
                    format!("{} {}", name.as_str(), version.version),
                )
                .with_codecs(target.codecs.clone())
                .with_minor(version.version.minor)
                .with_encoding_revision(version.encoding_revision),
            )
        };
        let module = create_module(major).expect("`select_major` checked the major");
        let mut files = self.generator.generate_schema(&module, options)?;

        if !target.migrations {
            return Ok(files);
        }

        for older_major in 1..major {
            let (Some(older), Some(newer)) =
                (create_module(older_major), create_module(older_major + 1))
            else {
                continue;
            };
            let rules = history.find_migration(older_major + 1).ok_or_else(|| {
                GenerationError::reject_folder(
                    folder,
                    format!("no migration to {}.x", older_major + 1),
                )
            })?;
            let migration = TypeMigration::new(older.schema, newer.schema, rules)
                .map_err(|error| GenerationError::reject_folder(folder, error))?;
            let source = Self::describe_migration(&history, &name, older_major);

            files.extend(self.generator.generate_schema_migration(
                &SchemaMigrationModule {
                    older,
                    newer,
                    migration: &migration,
                    source,
                },
                options,
            )?);
        }

        Ok(files)
    }

    fn generate_protocol_folder(
        &self,
        target: &Target,
        folder: &Path,
        options: &G::Options,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let role = target.role.ok_or_else(|| {
            GenerationError::reject_folder(
                folder,
                "a protocol's module serves one role; set `role = \"client\"` or `role = \"provider\"`",
            )
        })?;
        let history = Self::load::<Definition>(target, folder)?;
        let name = FolderName::from_folder(folder)?;
        let major = Self::select_major(target, folder, &history)?;
        let create_module = |module_major: u16| {
            let versions = history.find_major(module_major)?;

            Some(ProtocolModule::new(
                Self::create_module_name(&name, module_major, major),
                versions,
                role,
                format!("{} {}", name.as_str(), versions.latest().version),
            ))
        };
        let module = create_module(major).expect("`select_major` checked the major");
        let mut files = self.generator.generate_protocol(&module, options)?;

        if !target.migrations {
            return Ok(files);
        }

        for older_major in 1..major {
            let (Some(older), Some(newer)) =
                (create_module(older_major), create_module(older_major + 1))
            else {
                continue;
            };
            let source = Self::describe_migration(&history, &name, older_major);

            files.extend(self.generator.generate_protocol_migration(
                &ProtocolMigrationModule {
                    older,
                    newer,
                    source,
                },
                options,
            )?);
        }

        Ok(files)
    }
}

impl<G: DefinitionGenerator> FolderGenerator for LanguageFolderGenerator<G> {
    fn name(&self) -> &'static str {
        self.generator.name()
    }

    fn describe_support(&self) -> Support {
        self.generator.describe_support()
    }

    fn generate(&self, target: &Target) -> Result<Vec<OutputFile>, GenerationError> {
        self.verify(target)?;

        let options = self.parse_options(target)?;
        let mut files = self.generator.generate_target_files(&options)?;

        for folder in &target.folders {
            files.extend(match Self::find_kind(folder)? {
                FolderKind::Schema => self.generate_schema_folder(target, folder, &options)?,
                FolderKind::Protocol => self.generate_protocol_folder(target, folder, &options)?,
            });
        }

        Ok(files
            .into_iter()
            .map(|file| file.with_folder(&target.output))
            .collect())
    }
}
