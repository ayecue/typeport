use reman_protocol_client::ecosystem_client::{self, CheckOptions, CreateLockCommand};
use reman_schema::reman::{Argument, Command, Options};

use crate::repository::DefinitionRepository;

impl DefinitionRepository {
    fn check_options(&self, ecosystem: &str, options: &str) -> Option<String> {
        self.worker
            .call::<ecosystem_client::Reman, _, _>(CheckOptions {
                ecosystem: ecosystem.to_owned().into(),
                options: Options {
                    text: options.to_owned(),
                },
            })
            .unwrap()
            .problem
    }

    fn create_lock_command(
        &self,
        ecosystem: &str,
        options: &str,
        folders: &[&str],
    ) -> anyhow::Result<Command> {
        Ok(self
            .worker
            .call::<ecosystem_client::Reman, _, _>(CreateLockCommand {
                ecosystem: ecosystem.to_owned().into(),
                options: Options {
                    text: options.to_owned(),
                },
                folders: folders
                    .iter()
                    .map(|folder| (*folder).to_owned())
                    .collect::<Vec<_>>()
                    .into(),
            })?
            .command)
    }
}

#[test]
fn should_accept_a_lock_command_with_its_folders() {
    let repository = DefinitionRepository::start();

    assert_eq!(
        repository.check_options("duplex", "lock = \"typeport lock {folders}\"\n"),
        None
    );
}

#[test]
fn should_refuse_a_lock_command_without_its_folders() {
    let repository = DefinitionRepository::start();

    assert_eq!(
        repository.check_options("duplex", "lock = \"typeport lock\"\n"),
        Some("`lock` needs `{folders}`".to_owned())
    );
}

#[test]
fn should_refuse_an_option_of_another_name() {
    let repository = DefinitionRepository::start();
    let problem = repository
        .check_options("schema", "locks = \"typeport lock {folders}\"\n")
        .unwrap();

    assert!(
        problem.starts_with("the options of a definition language"),
        "{problem}"
    );
}

#[test]
fn should_give_each_folder_its_own_argument_of_the_lock_command() {
    let repository = DefinitionRepository::start();
    let command = repository
        .create_lock_command(
            "schema",
            "lock = \"typeport lock --with-imports {folders}\"\n",
            &["schemas/zeta", "schemas/alpha"],
        )
        .unwrap();

    assert_eq!(
        command,
        Command {
            program: "typeport".to_owned(),
            arguments: ["lock", "--with-imports", "schemas/zeta", "schemas/alpha"]
                .into_iter()
                .map(|argument| Argument::Text(argument.to_owned()))
                .collect(),
            environment: Vec::new(),
            folder: String::new(),
        }
    );
}

#[test]
fn should_refuse_to_lock_without_a_lock_command() {
    let repository = DefinitionRepository::start();
    let error = repository
        .create_lock_command("duplex", "", &["protocols/io"])
        .unwrap_err()
        .to_string();

    assert!(
        error.ends_with("set `lock` in [languages.duplex] to lock it on release"),
        "{error}"
    );
}
