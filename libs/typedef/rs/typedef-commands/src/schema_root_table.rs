use std::path::{Path, PathBuf};

use clap::Args;
use typedef_schema::SchemaLibrary;

#[derive(Debug, Args)]
pub struct SchemaRootTable {
    /// Folder to resolve imports in (default: the parent of each folder).
    #[arg(long = "root", global = true)]
    roots: Vec<PathBuf>,
}

impl SchemaRootTable {
    #[must_use]
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    #[must_use]
    pub fn create_library(&self, folders: &[PathBuf]) -> SchemaLibrary {
        if self.roots.is_empty() {
            let mut parents: Vec<PathBuf> = folders
                .iter()
                .filter_map(|folder| folder.parent().map(Path::to_owned))
                .collect();

            parents.dedup();

            return SchemaLibrary::new(parents);
        }

        SchemaLibrary::new(self.roots.clone())
    }
}
