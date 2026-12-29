mod generate;

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use clap::builder::PossibleValuesParser;
use clap::{Arg, CommandFactory, FromArgMatches, Parser, Subcommand};
use duplex_protocol::Definition;
use typedef_commands::{FolderOperation, HistoryCommand, HistoryRunner, LockPlan, SchemaRootTable};
use typedef_schema::{Schema, VersionedDefinition};
use typeport_generator_core::GeneratorRegistry;

use crate::generate::GenerateCommand;

/// Records the versions of schema and protocol folders in their `.history`, and generates code from them.
#[derive(Parser)]
#[command(name = "typeport", version)]
struct TypeportCli {
    #[command(subcommand)]
    command: TypeportCommand,
    #[command(flatten)]
    roots: SchemaRootTable,
}

#[derive(Subcommand)]
enum TypeportCommand {
    #[command(flatten)]
    History(HistoryCommand),
    Generate(Box<GenerateCommand>),
}

pub struct TypeportApp {
    registry: GeneratorRegistry,
}

impl TypeportApp {
    #[must_use]
    pub fn new(registry: GeneratorRegistry) -> Self {
        Self { registry }
    }

    #[must_use]
    pub fn create_builtin_registry() -> GeneratorRegistry {
        let registry = GeneratorRegistry::default();
        #[cfg(feature = "ts")]
        let registry = registry.with_language(typeport_generator_ts::TsGenerator);
        #[cfg(feature = "cs")]
        let registry = registry.with_language(typeport_generator_cs::CsGenerator);
        #[cfg(feature = "rs")]
        let registry = registry.with_language(typeport_generator_rs::RsGenerator);
        #[cfg(feature = "greyscript")]
        let registry = registry.with_language(typeport_generator_greyscript::GreyScriptGenerator);

        registry
    }

    pub fn run(&self) -> ExitCode {
        self.run_from(std::env::args_os())
    }

    pub fn run_from(
        &self,
        arguments: impl IntoIterator<Item = impl Into<OsString> + Clone>,
    ) -> ExitCode {
        let names: Vec<&'static str> = self.registry.list_names().collect();
        let command = TypeportCli::command().mut_subcommand("generate", |generate| {
            generate.mut_arg("language", |language: Arg| {
                language.value_parser(PossibleValuesParser::new(names))
            })
        });
        let cli = command
            .try_get_matches_from(arguments)
            .and_then(|matches| TypeportCli::from_arg_matches(&matches));

        match cli {
            Ok(cli) => self.run_command(cli),
            Err(error) => {
                let _ = error.print();

                if error.use_stderr() {
                    ExitCode::from(2)
                } else {
                    ExitCode::SUCCESS
                }
            }
        }
    }

    fn run_command(&self, cli: TypeportCli) -> ExitCode {
        match cli.command {
            TypeportCommand::History(command) => Self::run_history(command, &cli.roots),
            TypeportCommand::Generate(command) => command.run(&self.registry, cli.roots.roots()),
        }
    }

    fn run_history(command: HistoryCommand, roots: &SchemaRootTable) -> ExitCode {
        let (operation, folders) = match command.into_operation() {
            Ok(operation) => operation,
            Err(error) => {
                eprintln!("{error}");

                return ExitCode::FAILURE;
            }
        };
        let mut library = roots.create_library(&folders);
        let mut code = ExitCode::SUCCESS;

        if let FolderOperation::Lock { with_imports } = operation {
            let mut plan = LockPlan::default();
            let result = folders
                .iter()
                .try_for_each(|folder| {
                    if Self::has_protocol(folder) {
                        HistoryRunner::<Definition>::new(&mut library).plan_lock(
                            folder,
                            with_imports,
                            &mut plan,
                        )
                    } else {
                        HistoryRunner::<Schema>::new(&mut library).plan_lock(
                            folder,
                            with_imports,
                            &mut plan,
                        )
                    }
                })
                .and_then(|()| plan.apply());

            if let Err(error) = result {
                eprintln!("{error}");

                return ExitCode::FAILURE;
            }

            return ExitCode::SUCCESS;
        }

        for folder in &folders {
            let result = if Self::has_protocol(folder) {
                HistoryRunner::<Definition>::new(&mut library).run(operation.clone(), folder)
            } else {
                HistoryRunner::<Schema>::new(&mut library).run(operation.clone(), folder)
            };

            if let Err(error) = result {
                eprintln!("{error}");
                code = ExitCode::FAILURE;
            }
        }

        code
    }

    fn has_protocol(folder: &Path) -> bool {
        std::fs::read_dir(folder).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == Definition::EXTENSION)
            })
        })
    }
}
