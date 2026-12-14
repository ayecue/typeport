use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use reman_es_core::{Command, FileTree, Package, PathExt, VersionChange};
use serde::Deserialize;

/// Versions come from the last heading of the highest-numbered `.history/M.notes`.
pub struct DefinitionLayout {
    pub extensions: &'static [&'static str],
    pub claim: WorkspaceClaim,
}

pub enum WorkspaceClaim {
    Any(&'static str),
    All,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockOptions {
    lock: Option<String>,
}

impl DefinitionLayout {
    const FOLDERS: &str = "{folders}";
    const HISTORY_FOLDER: &str = ".history";
    const MODEL: &str = "model";
    const NOTES_EXTENSION: &str = "notes";
    const OPEN_MARK: &str = "(open)";

    pub fn find_workspaces(&self, files: &[PathBuf]) -> Vec<PathBuf> {
        let parent = |path: &Path| path.parent().map(Path::to_path_buf).unwrap_or_default();
        let folders_with_history = files
            .iter()
            .filter(|file| {
                file.parent()
                    .and_then(Path::file_name)
                    .is_some_and(|name| name == Self::HISTORY_FOLDER)
            })
            .map(|file| parent(&parent(file)))
            .collect::<BTreeSet<_>>();
        let mut models = BTreeMap::<PathBuf, BTreeSet<String>>::new();

        for file in files {
            let (Some(stem), Some(extension)) = (file.file_stem(), file.extension()) else {
                continue;
            };
            let folder = parent(file);
            let extension = extension.to_string_lossy().into_owned();

            if stem == Self::MODEL
                && (folders_with_history.contains(&folder)
                    || self.extensions.contains(&extension.as_str()))
            {
                models.entry(folder).or_default().insert(extension);
            }
        }

        let mut workspaces = BTreeMap::<PathBuf, BTreeSet<String>>::new();

        for (folder, extensions) in &models {
            let parent_folder = parent(folder);
            let adjacent_model_count = models
                .keys()
                .filter(|other| parent(other) == parent_folder)
                .count();
            let workspace = if adjacent_model_count > 1 {
                parent_folder
            } else {
                folder.clone()
            };

            workspaces
                .entry(workspace)
                .or_default()
                .extend(extensions.iter().cloned());
        }

        workspaces
            .into_iter()
            .filter(|(_, extensions)| match self.claim {
                WorkspaceClaim::Any(extension) => extensions.contains(extension),
                WorkspaceClaim::All => extensions
                    .iter()
                    .all(|extension| self.extensions.contains(&extension.as_str())),
            })
            .map(|(workspace, _)| workspace)
            .collect()
    }

    pub fn read_packages(&self, tree: &FileTree<'_>, workspace: &Path) -> Result<Vec<Package>> {
        let root = tree.root();
        let package_folders = if Self::read_version(root, workspace)?.is_some() {
            vec![workspace.to_owned()]
        } else {
            let mut package_folders = Vec::new();

            for entry in std::fs::read_dir(root.join(workspace))? {
                let entry = entry?;

                if entry.file_type()?.is_dir() {
                    package_folders.push(workspace.join(entry.file_name()));
                }
            }

            package_folders.sort();

            package_folders
        };
        let mut packages = Vec::new();

        for folder in package_folders {
            let Some(version) = Self::read_version(root, &folder)? else {
                continue;
            };

            let name = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .with_context(|| format!("the definition {} has no name", folder.to_slash()))?;

            packages.push(Package {
                name,
                path: folder,
                version: Some(version),
                version_group: None,
                dependencies: Vec::new(),
                references: Vec::new(),
                is_private: false,
                binary: false,
                library: true,
            });
        }

        Ok(packages)
    }

    pub fn write_versions(&self, changes: &[VersionChange<'_>]) -> Result<()> {
        if let Some(change) = changes.first() {
            bail!(
                "{}: a definition's version comes from its history; record {} with `typeport commit` instead",
                change.package.path.to_slash(),
                change.version
            );
        }

        Ok(())
    }

    pub fn has_open_version(&self, root: &Path, package: &Package) -> Result<bool> {
        Ok(Self::read_newest_heading(root, &package.path)?
            .is_some_and(|heading| heading.split_whitespace().nth(1) == Some(Self::OPEN_MARK)))
    }

    pub fn read_imports(&self, root: &Path, package: &Package) -> Result<Vec<String>> {
        let mut imports = Vec::new();

        for extension in self.extensions {
            let path = root
                .join(&package.path)
                .join(Self::MODEL)
                .with_extension(extension);

            if !path.is_file() {
                continue;
            }

            for line in std::fs::read_to_string(&path)?.lines() {
                if let Some(name) = line
                    .strip_prefix("use ")
                    .and_then(|tail| tail.split([' ', ';']).next())
                    .filter(|name| !name.is_empty())
                {
                    imports.push(name.replace('_', "-"));
                }
            }
        }

        Ok(imports)
    }

    pub fn check_options(&self, options: &toml::Table) -> Result<()> {
        let options = Self::read_options(options)?;

        if options
            .lock
            .is_some_and(|lock| !lock.contains(Self::FOLDERS))
        {
            bail!("`lock` needs `{}`", Self::FOLDERS);
        }

        Ok(())
    }

    /// `lock` runs without a shell; `{folders}` expands to one argument per folder.
    pub fn lock_command(
        &self,
        name: &str,
        options: &toml::Table,
        folders: &[PathBuf],
    ) -> Result<Command> {
        let Some(lock) = Self::read_options(options)?.lock else {
            bail!("set `lock` in [languages.{name}] to lock it on release");
        };
        let lock_words = lock.split_whitespace().collect::<Vec<_>>();
        let [program, arguments @ ..] = lock_words.as_slice() else {
            bail!("`lock` in [languages.{name}] is empty");
        };
        let mut command = Command::new(program, PathBuf::new());

        for argument in arguments {
            command = match *argument {
                Self::FOLDERS => command.arguments(folders.iter().map(|folder| folder.to_slash())),
                argument => command.argument(argument),
            };
        }

        Ok(command)
    }

    fn read_options(options: &toml::Table) -> Result<LockOptions> {
        options
            .clone()
            .try_into()
            .context("the options of a definition language")
    }

    fn read_version(root: &Path, folder: &Path) -> Result<Option<String>> {
        Ok(Self::read_newest_heading(root, folder)?
            .and_then(|heading| heading.split_whitespace().next().map(str::to_owned)))
    }

    fn read_newest_heading(root: &Path, folder: &Path) -> Result<Option<String>> {
        let history = root.join(folder).join(Self::HISTORY_FOLDER);
        let mut highest_major: Option<u64> = None;

        if !history.is_dir() {
            return Ok(None);
        }

        for entry in std::fs::read_dir(&history)? {
            let name = PathBuf::from(entry?.file_name());

            if name
                .extension()
                .is_none_or(|extension| extension != Self::NOTES_EXTENSION)
            {
                continue;
            }

            if let Some(major) = name
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.parse().ok())
            {
                highest_major = highest_major.max(Some(major));
            }
        }

        let Some(major) = highest_major else {
            return Ok(None);
        };
        let notes =
            std::fs::read_to_string(history.join(format!("{major}.{}", Self::NOTES_EXTENSION)))?;

        Ok(notes
            .lines()
            .rev()
            .filter_map(|line| line.strip_prefix("# "))
            .find(|heading| !heading.trim().is_empty())
            .map(str::to_owned))
    }
}
