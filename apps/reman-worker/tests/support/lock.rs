use reman_protocol_client::ecosystem_client::{self, CheckOptions, CreateLockCommand};
use reman_schema::reman::{Command, Options};

use crate::support::repository::DefinitionRepository;

impl DefinitionRepository {
    pub fn check_options(&self, ecosystem: &str, options: &str) -> Option<String> {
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

    pub fn create_lock_command(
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
