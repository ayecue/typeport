use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use reman_es_core::{Command, FileTree, Package, PathExt, VersionChange};
use serde::Deserialize;
use typedef_schema_definition::{Name, SchemaParser, TokenKind};
use typedef_schema_history::HistoryFolder;

/// Versions and lock state come from the same history records as the CLI.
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
        let mut sibling_counts = BTreeMap::new();

        for folder in models.keys() {
            *sibling_counts
                .entry(folder.parent().unwrap_or_else(|| Path::new("")))
                .or_insert(0usize) += 1;
        }

        for (folder, extensions) in &models {
            let parent_folder = folder.parent().unwrap_or_else(|| Path::new(""));
            let workspace = if sibling_counts[parent_folder] > 1 {
                parent_folder.to_owned()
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
        let package_folders = if let Some(version) = Self::read_version(root, workspace)? {
            vec![(workspace.to_owned(), version)]
        } else {
            let mut package_folders = Vec::new();

            for entry in std::fs::read_dir(root.join(workspace))? {
                let entry = entry?;

                let folder = workspace.join(entry.file_name());

                if entry.file_type()?.is_dir()
                    && let Some(version) = Self::read_version(root, &folder)?
                {
                    package_folders.push((folder, version));
                }
            }

            package_folders.sort();

            package_folders
        };
        let mut packages = Vec::new();

        for (folder, version) in package_folders {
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
        Ok(HistoryFolder::load(&root.join(&package.path))?
            .open()
            .is_some())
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

            let source = std::fs::read_to_string(&path)?;
            let mut parser = SchemaParser::new(&source, &[])?;

            while parser.peek().kind != TokenKind::End {
                if parser.is_keyword("use") {
                    // Capture built-ins (core and typedef) as well as schema dependencies.
                    let name = parser.peek_next().kind.clone();

                    parser
                        .parse_use()
                        .with_context(|| path.display().to_string())?;
                    if let TokenKind::Ident(name) = name {
                        imports.push(Name::from_snake(&name).to_kebab());
                    }
                } else if *extension == "protocol" {
                    // Protocols declare all imports before the protocol body.
                    break;
                } else {
                    let docs = parser.parse_docs();
                    let tags = parser.parse_tags()?;

                    if !parser.parse_item(docs, tags)? {
                        bail!("{}: expected a schema declaration", path.display());
                    }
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
        Ok(HistoryFolder::load(&root.join(folder))?
            .newest()
            .map(|record| record.version.to_string()))
    }
}
