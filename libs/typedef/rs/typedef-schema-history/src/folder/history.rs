use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use typedef_schema_definition::{Version, VersionMigration};

use crate::{
    Entry, EntryKind, HistoryDefinition, HistoryError, HistoryForm, MajorChangelog, MajorData,
    MajorFooter, VersionLock, VersionRecord,
};

pub const HISTORY_FOLDER: &str = ".history";
pub const MODEL_NAME: &str = "model";

#[derive(Debug, Clone, PartialEq)]
pub struct VersionReplay {
    pub version: Version,
    pub lock: Option<VersionLock>,
    pub entries: Vec<Entry>,
    pub migration: Option<VersionMigration>,
    pub encoding_revision: u32,
}

/// Versions are sorted, each major is a model followed by consecutive patches, and only the newest is open.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryFolder {
    folder: PathBuf,
    files: Vec<VersionRecord>,
    footers: BTreeMap<u16, MajorFooter>,
}

impl HistoryFolder {
    pub fn load(folder: &Path) -> Result<Self, HistoryError> {
        let history = folder.join(HISTORY_FOLDER);
        let mut files = Vec::new();
        let mut footers = BTreeMap::new();

        if history.is_dir() {
            let read_error = |source| HistoryError::Read {
                file: history.clone(),
                source,
            };

            for item in std::fs::read_dir(&history).map_err(read_error)? {
                let path = item.map_err(read_error)?.path();
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();

                if MajorChangelog::parse_file_name(&name).is_some() {
                    continue;
                }

                let Some(major) = MajorData::parse_file_name(&name) else {
                    return Err(HistoryError::File {
                        file: path,
                        reason: "expected a name such as `1.data` or `1.notes`".to_owned(),
                    });
                };
                let bytes = std::fs::read(&path).map_err(|source| HistoryError::Read {
                    file: path.clone(),
                    source,
                })?;

                let data = MajorData::parse(&path, &bytes)?;

                if data.major != major {
                    return Err(HistoryError::File {
                        file: path,
                        reason: format!("contains major {}, but its name says {major}", data.major),
                    });
                }

                files.extend(data.files);
                footers.insert(major, data.footer);
            }
        }

        files.sort_by_key(|file| file.version);

        let history = Self {
            folder: folder.to_owned(),
            files,
            footers,
        };

        history.verify()?;

        Ok(history)
    }

    #[must_use]
    pub fn from_files(folder: &Path, files: Vec<VersionRecord>) -> Self {
        Self {
            folder: folder.to_owned(),
            files,
            footers: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    #[must_use]
    pub fn files(&self) -> &[VersionRecord] {
        &self.files
    }

    #[must_use]
    pub fn footer(&self, major: u16) -> Option<&MajorFooter> {
        self.footers.get(&major)
    }

    pub fn set_footer(&mut self, major: u16, footer: MajorFooter) {
        self.footers.insert(major, footer);
    }

    pub fn write_footer(&mut self, major: u16, footer: MajorFooter) -> Result<(), HistoryError> {
        self.set_footer(major, footer);

        self.write_major(major)
    }

    #[must_use]
    pub fn newest(&self) -> Option<&VersionRecord> {
        self.files.last()
    }

    #[must_use]
    pub fn newest_release(&self) -> Option<&VersionRecord> {
        self.files.iter().rev().find(|file| file.lock.is_some())
    }

    #[must_use]
    pub fn open(&self) -> Option<&VersionRecord> {
        self.newest().filter(|file| file.lock.is_none())
    }

    pub fn open_mut(&mut self) -> Option<&mut VersionRecord> {
        self.files.last_mut().filter(|file| file.lock.is_none())
    }

    pub fn verify(&self) -> Result<(), HistoryError> {
        let mut previous: Option<&VersionRecord> = None;

        for (index, file) in self.files.iter().enumerate() {
            let previous_hash = match previous {
                Some(previous) if previous.version.major == file.version.major => {
                    if file.version.minor != previous.version.minor + 1 {
                        return Err(self.create_error(&format!(
                            "{} follows {}; the minors of a major are consecutive",
                            file.version, previous.version
                        )));
                    }

                    previous.lock.map(|lock| lock.hash)
                }
                _ if file.form() == HistoryForm::Patch => {
                    return Err(self.create_error(&format!(
                        "{} is a patch without the model of major {}",
                        file.version, file.version.major
                    )));
                }
                _ => None,
            };

            if file.lock.is_none() && index + 1 != self.files.len() {
                return Err(self.create_error(&format!(
                    "{} is open, but only the newest version may be open",
                    file.version
                )));
            }

            if file
                .lock
                .is_some_and(|lock| !file.verify_hash(previous_hash, lock.hash))
            {
                return Err(self.create_error(&format!(
                    "{} is locked, but its entries don't match its hash; a locked version can't change",
                    file.version
                )));
            }

            previous = Some(file);
        }

        Ok(())
    }

    #[must_use]
    pub fn replay(&self, is_setting: fn(EntryKind) -> bool) -> Vec<VersionReplay> {
        let mut versions: Vec<VersionReplay> = Vec::with_capacity(self.files.len());

        for file in &self.files {
            let entries = match (file.form(), versions.last()) {
                (HistoryForm::Patch, Some(previous)) => {
                    Self::apply_patch(previous.entries.clone(), &file.entries, is_setting)
                }
                _ => file.entries.clone(),
            };

            versions.push(VersionReplay {
                version: file.version,
                lock: file.lock,
                entries,
                migration: file.migration.clone(),
                encoding_revision: file.encoding_revision,
            });
        }

        versions
    }

    pub fn write_file(&mut self, file: VersionRecord) -> Result<(), HistoryError> {
        let major = file.version.major;

        match self
            .files
            .iter_mut()
            .find(|current| current.version == file.version)
        {
            Some(current) => *current = file,
            None => {
                self.files.push(file);
                self.files.sort_by_key(|file| file.version);
            }
        }

        self.write_major(major)
    }

    pub fn remove_open(&mut self) -> Result<(), HistoryError> {
        let Some(open) = self.open() else {
            return Ok(());
        };
        let major = open.version.major;

        self.files.pop();

        self.write_major(major)
    }

    /// Regenerates every `M.notes` from the data files.
    pub fn write_notes<D: HistoryDefinition>(&self) -> Result<(), HistoryError> {
        let history = self.folder.join(HISTORY_FOLDER);

        for notes in self.generate_notes::<D>() {
            Self::write_notes_file(&history, notes)?;
        }

        Ok(())
    }

    pub fn check_notes<D: HistoryDefinition>(&self) -> Result<(), HistoryError> {
        let history = self.folder.join(HISTORY_FOLDER);

        if !history.is_dir() {
            return Ok(());
        }

        let read_error = |source| HistoryError::Read {
            file: history.clone(),
            source,
        };
        let mut expected = BTreeMap::new();

        for notes in self.generate_notes::<D>() {
            let path = history.join(MajorChangelog::file_name(notes.major));

            expected.insert(path, notes.into_text());
        }

        for item in std::fs::read_dir(&history).map_err(read_error)? {
            let path = item.map_err(read_error)?.path();

            if path
                .extension()
                .is_some_and(|ext| ext == MajorChangelog::EXTENSION)
                && !expected.contains_key(&path)
            {
                return Err(HistoryError::File {
                    file: path,
                    reason: "notes without a corresponding history data file".into(),
                });
            }
        }

        for (path, text) in expected {
            if !path.is_file()
                || std::fs::read_to_string(&path)
                    .map_err(|source| HistoryError::Read {
                        file: path.clone(),
                        source,
                    })?
                    .replace("\r\n", "\n")
                    != text
            {
                return Err(HistoryError::File {
                    file: path,
                    reason: format!(
                        "missing or stale notes; run `typeport commit {}` to refresh them",
                        self.folder.display()
                    ),
                });
            }
        }

        Ok(())
    }

    fn generate_notes<D: HistoryDefinition>(&self) -> Vec<MajorChangelog> {
        let mut changelogs = Vec::new();
        let replay = self.replay(D::is_setting);
        let mut previous: Option<&VersionReplay> = None;
        let mut notes: Option<MajorChangelog> = None;

        for version in &replay {
            if notes
                .as_ref()
                .is_some_and(|notes| notes.major != version.version.major)
            {
                changelogs.push(notes.take().expect("notes of a major"));
            }

            notes
                .get_or_insert_with(|| MajorChangelog::new(version.version.major))
                .add_version::<D>(previous, version);
            previous = Some(version);
        }

        changelogs.extend(notes);

        changelogs
    }

    fn write_notes_file(history: &Path, notes: MajorChangelog) -> Result<(), HistoryError> {
        let path = history.join(MajorChangelog::file_name(notes.major));

        std::fs::write(&path, notes.into_text())
            .map_err(|source| HistoryError::Write { file: path, source })
    }

    fn write_major(&self, major: u16) -> Result<(), HistoryError> {
        let history = self.folder.join(HISTORY_FOLDER);
        let path = history.join(MajorData::file_name(major));
        let write_error = |source| HistoryError::Write {
            file: path.clone(),
            source,
        };
        let files: Vec<VersionRecord> = self
            .files
            .iter()
            .filter(|file| file.version.major == major)
            .cloned()
            .collect();

        if files.is_empty() {
            let notes = history.join(MajorChangelog::file_name(major));

            for file in [&path, &notes] {
                if file.exists() {
                    std::fs::remove_file(file).map_err(|source| HistoryError::Write {
                        file: file.clone(),
                        source,
                    })?;
                }
            }

            return Ok(());
        }

        std::fs::create_dir_all(&history).map_err(write_error)?;

        std::fs::write(
            &path,
            MajorData {
                major,
                files,
                footer: self.footers.get(&major).cloned().unwrap_or_default(),
            }
            .to_bytes(),
        )
        .map_err(write_error)
    }

    #[must_use]
    pub fn find_previous_hash(&self, version: Version) -> Option<u32> {
        self.files
            .iter()
            .rev()
            .find(|file| file.version.major == version.major && file.version < version)
            .and_then(|file| file.lock)
            .map(|lock| lock.hash)
    }

    /// A setting of `patch`, as `is_setting` selects them, replaces the entry of the same kind and path.
    #[must_use]
    pub fn apply_patch(
        mut entries: Vec<Entry>,
        patch: &[Entry],
        is_setting: fn(EntryKind) -> bool,
    ) -> Vec<Entry> {
        for entry in patch {
            let setting = is_setting(entry.kind)
                .then(|| {
                    entries
                        .iter_mut()
                        .find(|current| current.kind == entry.kind && current.path == entry.path)
                })
                .flatten();

            match setting {
                Some(current) => *current = entry.clone(),
                None => entries.push(entry.clone()),
            }
        }

        entries
    }

    fn create_error(&self, reason: &str) -> HistoryError {
        HistoryError::Folder {
            folder: self.folder.join(HISTORY_FOLDER),
            reason: reason.to_owned(),
        }
    }
}
