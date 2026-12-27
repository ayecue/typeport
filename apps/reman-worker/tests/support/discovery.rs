use reman_protocol_client::ecosystem_client::{self, FindWorkspaces, ReadPackages};

use crate::support::repository::DefinitionRepository;

impl DefinitionRepository {
    pub fn find_workspaces(&self, ecosystem: &str) -> Vec<String> {
        self.worker
            .collect::<ecosystem_client::Reman, _, _>(FindWorkspaces {
                ecosystem: ecosystem.to_owned().into(),
                build_folders: vec!["target".to_owned()].into(),
                files: self.list_files().into(),
            })
            .unwrap()
            .into_iter()
            .map(|workspace| workspace.path)
            .collect()
    }

    pub fn read_packages(&self, ecosystem: &str, workspace: &str) -> Vec<String> {
        self.worker
            .collect::<ecosystem_client::Reman, _, _>(ReadPackages {
                ecosystem: ecosystem.to_owned().into(),
                build_folders: vec!["target".to_owned()].into(),
                workspaces: vec![workspace.to_owned()].into(),
            })
            .unwrap()
            .into_iter()
            .flat_map(|workspace| workspace.workspace.packages)
            .map(|package| {
                format!(
                    "{} {} {}",
                    package.name,
                    package.path,
                    package.version.unwrap_or_default()
                )
            })
            .collect()
    }
}
