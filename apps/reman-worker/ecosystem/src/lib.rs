mod layout;

use std::path::{Path, PathBuf};

use anyhow::Result;
use reman_es_core::{
    Command, Ecosystem, FileEditor, FileTree, Package, PackageDiscovery, VersionChange,
    VersionScheme, VersionSource,
};

use crate::layout::{DefinitionLayout, WorkspaceClaim};

pub struct DefinitionEcosystem {
    name: &'static str,
    layout: DefinitionLayout,
}

impl DefinitionEcosystem {
    pub const DUPLEX: DefinitionEcosystem = DefinitionEcosystem {
        name: "duplex",
        layout: DefinitionLayout {
            extensions: &["protocol", "schema"],
            claim: WorkspaceClaim::Any("protocol"),
        },
    };
    pub const SCHEMA: DefinitionEcosystem = DefinitionEcosystem {
        name: "schema",
        layout: DefinitionLayout {
            extensions: &["schema"],
            claim: WorkspaceClaim::All,
        },
    };
}

impl Ecosystem for DefinitionEcosystem {
    fn name(&self) -> &str {
        self.name
    }

    fn prefix(&self) -> &str {
        self.name
    }

    fn version_scheme(&self) -> &dyn VersionScheme {
        self
    }

    fn discovery(&self) -> Option<&dyn PackageDiscovery> {
        Some(self)
    }

    fn check_options(&self, options: &toml::Table) -> Result<()> {
        self.layout.check_options(options)
    }
}

impl PackageDiscovery for DefinitionEcosystem {
    fn find_workspaces(&self, _tree: &FileTree<'_>, files: &[PathBuf]) -> Result<Vec<PathBuf>> {
        Ok(self.layout.find_workspaces(files))
    }

    fn packages(&self, tree: &FileTree<'_>, workspace: &Path) -> Result<Vec<Package>> {
        self.layout.read_packages(tree, workspace)
    }
}

impl VersionScheme for DefinitionEcosystem {
    fn source(&self) -> VersionSource {
        VersionSource::History
    }

    fn write_versions(
        &self,
        changes: &[VersionChange<'_>],
        _edits: &mut dyn FileEditor,
    ) -> Result<()> {
        self.layout.write_versions(changes)
    }

    fn has_open_version(&self, root: &Path, package: &Package) -> Result<bool> {
        self.layout.has_open_version(root, package)
    }

    fn read_imports(&self, root: &Path, package: &Package) -> Result<Vec<String>> {
        self.layout.read_imports(root, package)
    }

    fn lock_command(&self, options: &toml::Table, folders: &[PathBuf]) -> Result<Command> {
        self.layout.lock_command(self.name, options, folders)
    }
}
