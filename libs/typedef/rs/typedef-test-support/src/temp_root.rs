use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use typedef_schema::{Schema, SchemaLibrary, VersionedDefinition};

use crate::HistoryRecorder;

pub struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    pub fn new(parent: impl AsRef<Path>) -> Self {
        let parent = parent.as_ref();

        fs::create_dir_all(parent).expect("the temporary parent directory exists");

        let pid = std::process::id();
        let mut index = 0;

        loop {
            let path = parent.join(format!("typeport-{pid}-{index}"));

            match fs::create_dir(&path) {
                Ok(()) => return Self { path },
                Err(error) if error.kind() == ErrorKind::AlreadyExists => index += 1,
                Err(error) => panic!("{}: {error}", path.display()),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write(&self, relative: &str, content: &str) -> PathBuf {
        // Collecting the components replaces each `/` with the separator of the platform.
        let path: PathBuf = self.path.join(relative).components().collect();

        fs::create_dir_all(path.parent().expect("a file path")).expect("create parent directory");
        fs::write(&path, content).expect("write fixture");

        path
    }

    pub fn library(&self) -> SchemaLibrary {
        SchemaLibrary::new([self.path.clone()])
    }

    pub fn record_model<D: VersionedDefinition>(
        &self,
        name: &str,
        versions: &[(&str, &str)],
    ) -> PathBuf {
        let folder = self.path.join(name);

        HistoryRecorder::new(&mut self.library()).record::<D>(&folder, versions);

        folder
    }

    pub fn record_schema(&self, name: &str, versions: &[(&str, &str)]) -> PathBuf {
        self.record_model::<Schema>(name, versions)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
