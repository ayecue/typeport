use reman_protocol_client::ecosystem_client::{self, ReadPackages};
use reman_schema::reman::Package;

use crate::support::repository::DefinitionRepository;

impl DefinitionRepository {
    pub fn read_package(&self, ecosystem: &str, workspace: &str) -> Package {
        self.worker
            .collect::<ecosystem_client::Reman, _, _>(ReadPackages {
                ecosystem: ecosystem.to_owned().into(),
                build_folders: Vec::new().into(),
                workspaces: vec![workspace.to_owned()].into(),
            })
            .unwrap()
            .remove(0)
            .workspace
            .packages
            .remove(0)
    }
}
