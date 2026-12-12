use std::path::{Path, PathBuf};

use anyhow::Result;
use reman_es_core::{
    Ecosystem, FileEditor, FileTree, Package, PackageDiscovery, VersionChange, VersionScheme,
    VersionSource,
};
use reman_es_schema::{DefinitionLayout, WorkspaceClaim};

pub struct Duplex;

impl Duplex {
    const DEFINITIONS: DefinitionLayout = DefinitionLayout {
        extensions: &["protocol", "schema"],
        claim: WorkspaceClaim::Any("protocol"),
    };
}

impl Ecosystem for Duplex {
    fn name(&self) -> &str {
        "duplex"
    }

    fn prefix(&self) -> &str {
        "duplex"
    }

    fn version_scheme(&self) -> &dyn VersionScheme {
        self
    }

    fn discovery(&self) -> Option<&dyn PackageDiscovery> {
        Some(self)
    }

    fn check_options(&self, options: &toml::Table) -> Result<()> {
        Self::DEFINITIONS.check_options(options)
    }
}

impl PackageDiscovery for Duplex {
    fn find_workspaces(&self, _tree: &FileTree<'_>, files: &[PathBuf]) -> Result<Vec<PathBuf>> {
        Ok(Self::DEFINITIONS.find_workspaces(files))
    }

    fn packages(&self, tree: &FileTree<'_>, workspace: &Path) -> Result<Vec<Package>> {
        Self::DEFINITIONS.read_packages(tree, workspace)
    }
}

impl VersionScheme for Duplex {
    fn source(&self) -> VersionSource {
        VersionSource::History
    }

    fn write_versions(
        &self,
        changes: &[VersionChange<'_>],
        _edits: &mut dyn FileEditor,
    ) -> Result<()> {
        Self::DEFINITIONS.write_versions(changes)
    }

    fn has_open_version(&self, root: &Path, package: &Package) -> Result<bool> {
        Self::DEFINITIONS.has_open_version(root, package)
    }

    fn read_imports(&self, root: &Path, package: &Package) -> Result<Vec<String>> {
        Self::DEFINITIONS.read_imports(root, package)
    }

    fn lock_command(&self, options: &toml::Table, folders: &str) -> Result<String> {
        Self::DEFINITIONS.render_lock_command(self.name(), options, folders)
    }
}
