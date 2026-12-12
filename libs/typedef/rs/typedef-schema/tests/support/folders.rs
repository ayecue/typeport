use std::path::{Path, PathBuf};

use typedef_schema::{MODEL_NAME, Schema, VersionedDefinition};

pub fn find_schema_folders(folder: &Path, folders: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            find_schema_folders(&path, folders);
        }
    }

    if folder
        .join(format!("{MODEL_NAME}.{}", Schema::EXTENSION))
        .is_file()
    {
        folders.push(folder.to_owned());
    }
}
