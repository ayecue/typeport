use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use typeport_generator_core::{
    CodecSet, FileState, GenerationConfig, GenerationError, GeneratorRegistry, MigrationMode,
    OutputFile, Target,
};

/// Generates code from schema and protocol folders.
///
/// Without a language, it generates every target of the nearest `typeport.toml`; with a language but no folders,
/// that language's targets. With a language and folders, it generates them alone. The flags override what the file
/// sets.
#[derive(Debug, Args)]
pub struct GenerateCommand {
    /// A registered language.
    #[arg(index = 1)]
    language: Option<String>,
    /// Schema and protocol folders.
    #[arg(index = 2)]
    folders: Vec<PathBuf>,
    /// The folder the files are written to (default: the current folder).
    #[arg(long)]
    out: Option<PathBuf>,
    /// The codecs of schema types, such as `binary` or `json`; repeat or separate with commas.
    #[arg(long = "codec", value_delimiter = ',')]
    codecs: Vec<String>,
    /// The major to generate (default: the newest).
    #[arg(long)]
    major: Option<u16>,
    /// The peer a protocol module serves, `client` or `provider`; protocol folders need one.
    #[arg(long)]
    role: Option<String>,
    /// Also the older majors and the migrations between them.
    #[arg(long)]
    migrations: bool,
    /// Migration generation mode: `none`, `automatic`, `manual`, or `types`.
    #[arg(long = "migration-mode")]
    migration_mode: Option<String>,
    /// A language option as NAME=VALUE, such as `namespace=App.{Name}`; VALUE is a TOML value or a string.
    #[arg(long = "option", short = 'o')]
    options: Vec<String>,
    /// The `typeport.toml` to read (default: the nearest in the current folder or above).
    #[arg(long)]
    config: Option<PathBuf>,
    /// Fails, writing nothing, when a file differs from what the command writes.
    #[arg(long)]
    check: bool,
}

impl GenerateCommand {
    pub fn run(&self, registry: &GeneratorRegistry, roots: &[PathBuf]) -> ExitCode {
        match self
            .create_targets(roots)
            .and_then(|targets| self.write(registry, &targets))
        {
            Ok(code) => code,
            Err(error) => {
                eprintln!("{error}");

                ExitCode::FAILURE
            }
        }
    }

    fn create_targets(&self, roots: &[PathBuf]) -> Result<Vec<Target>, GenerationError> {
        let mut targets = match &self.language {
            Some(language) if !self.folders.is_empty() => vec![Target::new(
                language.clone(),
                self.folders.clone(),
                PathBuf::from("."),
            )],
            _ => self.load_config()?,
        };

        for target in &mut targets {
            self.override_target(target, roots)?;
        }

        Ok(targets)
    }

    fn load_config(&self) -> Result<Vec<Target>, GenerationError> {
        let current = std::env::current_dir().map_err(|source| GenerationError::Io {
            path: PathBuf::from("."),
            source,
        })?;
        let path = match &self.config {
            Some(path) => path.clone(),
            None => GenerationConfig::find(&current)
                .ok_or_else(|| GenerationError::MissingConfig(current.clone()))?,
        };

        Ok(GenerationConfig::load(&path)?
            .into_iter()
            .filter(|target| {
                self.language
                    .as_ref()
                    .is_none_or(|language| &target.language == language)
            })
            .collect())
    }

    fn override_target(
        &self,
        target: &mut Target,
        roots: &[PathBuf],
    ) -> Result<(), GenerationError> {
        if !roots.is_empty() {
            target.roots = roots.to_vec();
        }

        if let Some(out) = &self.out {
            target.output.clone_from(out);
        }

        if !self.codecs.is_empty() {
            target.codecs = CodecSet::parse(&self.codecs).map_err(GenerationError::Definition)?;
        }

        if self.major.is_some() {
            target.major = self.major;
        }

        if let Some(role) = &self.role {
            target.role = Some(Target::parse_role(role).map_err(GenerationError::Definition)?);
        }

        target.migrations |= self.migrations;

        if let Some(mode) = &self.migration_mode {
            if mode == "none" {
                target.migrations = false;
                target.migration_mode = MigrationMode::Automatic;
            } else {
                target.migrations = true;
                target.migration_mode =
                    MigrationMode::parse(mode).map_err(GenerationError::Definition)?;
            }
        }

        for option in &self.options {
            target.insert_option(option)?;
        }

        Ok(())
    }

    fn write(
        &self,
        registry: &GeneratorRegistry,
        targets: &[Target],
    ) -> Result<ExitCode, GenerationError> {
        let mut files: Vec<OutputFile> = Vec::new();
        let mut destinations = HashMap::<PathBuf, (usize, usize)>::new();
        let current = std::env::current_dir().map_err(|source| GenerationError::Io {
            path: PathBuf::from("."),
            source,
        })?;

        for (index, target) in targets.iter().enumerate() {
            for file in registry.generate(target)? {
                let path = Self::resolve_destination(&current.join(&file.path));

                if let Some(&(previous, producer)) = destinations.get(&path) {
                    if files[previous].text != file.text {
                        return Err(GenerationError::Definition(format!(
                            "{}: conflicting output from target {} ({}) and target {} ({})",
                            path.display(),
                            producer + 1,
                            targets[producer].language,
                            index + 1,
                            target.language
                        )));
                    }

                    continue;
                }

                destinations.insert(path, (files.len(), index));
                files.push(file);
            }
        }

        if self.check {
            let stale: Vec<_> = files
                .iter()
                .filter(|file| file.compare() != FileState::Current)
                .collect();

            for file in &stale {
                eprintln!("{}: out of date", file.display_path(&current));
            }

            if stale.is_empty() {
                return Ok(ExitCode::SUCCESS);
            }

            eprintln!(
                "run `{}` to update {} file(s)",
                Self::describe_command(),
                stale.len()
            );

            return Ok(ExitCode::FAILURE);
        }

        for file in &files {
            if file.write()? {
                println!("{}", file.display_path(&current));
            }
        }

        Ok(ExitCode::SUCCESS)
    }

    /// Resolve existing symlinks before normalizing `..` in output folders that do not exist yet.
    fn resolve_destination(path: &Path) -> PathBuf {
        let mut destination = PathBuf::new();

        for part in path.components() {
            match part {
                Component::ParentDir => {
                    destination.pop();
                }
                Component::CurDir => {}
                _ => {
                    destination.push(part);
                    if let Ok(canonical_path) = destination.canonicalize() {
                        destination = canonical_path;
                    }
                }
            }
        }

        destination
    }

    fn describe_command() -> String {
        std::env::args()
            .filter(|argument| argument != "--check")
            .enumerate()
            .map(|(index, argument)| {
                if index == 0 {
                    "typeport".to_owned()
                } else {
                    argument
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}
