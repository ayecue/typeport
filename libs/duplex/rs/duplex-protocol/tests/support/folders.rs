use std::path::{Path, PathBuf};

use typedef_schema::SchemaLibrary;

const EXTENSION: &str = "protocol";

pub const EXTERNAL_FOLDERS: [&str; 2] = [
    "duplex-transport-worker/test/support/echo",
    "duplex-transport-worker/test/support/offered-echo",
];

pub struct DefinitionFolders;

impl DefinitionFolders {
    pub fn collect() -> Vec<PathBuf> {
        let mut folders = Vec::new();

        Self::collect_under(
            &Path::new(env!("TYPEPORT_TESTS")).join("duplex/fixtures"),
            &mut folders,
        );
        folders.extend(EXTERNAL_FOLDERS.map(|folder| Path::new(env!("DUPLEX_TS")).join(folder)));
        folders.sort();

        folders
    }

    fn collect_under(folder: &Path, definition_folders: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        let mut has_definitions = false;

        for entry in entries.flatten() {
            let path = entry.path();

            if path.is_dir() {
                Self::collect_under(&path, definition_folders);
            } else if path
                .extension()
                .is_some_and(|extension| extension == EXTENSION)
            {
                has_definitions = true;
            }
        }

        if has_definitions {
            definition_folders.push(folder.to_owned());
        }
    }

    /// The parent folder resolves imports between sibling fixtures.
    pub fn create_library(folder: &Path) -> SchemaLibrary {
        let roots = [Path::new(env!("DUPLEX"))]
            .into_iter()
            .chain(folder.parent())
            .map(Path::to_owned);

        SchemaLibrary::new(roots)
    }
}
