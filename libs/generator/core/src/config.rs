use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{CodecSet, GenerationError, MigrationMode, Target};

/// Paths in `typeport.toml` are relative to the file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerationConfig {
    #[serde(default)]
    roots: Vec<PathBuf>,
    #[serde(default, rename = "target")]
    targets: Vec<TargetConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum MigrationsConfig {
    Flag(bool),
    Mode(String),
}

impl Default for MigrationsConfig {
    fn default() -> Self {
        Self::Flag(false)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetConfig {
    language: String,
    folders: Vec<PathBuf>,
    output: PathBuf,
    #[serde(default)]
    codecs: Vec<String>,
    major: Option<u16>,
    role: Option<String>,
    #[serde(default)]
    migrations: MigrationsConfig,
    #[serde(default)]
    migration_pairs: Vec<[u16; 2]>,
    roots: Option<Vec<PathBuf>>,
    #[serde(default)]
    options: toml::Table,
}

impl GenerationConfig {
    pub const FILE_NAME: &'static str = "typeport.toml";

    #[must_use]
    pub fn find(folder: &Path) -> Option<PathBuf> {
        folder
            .ancestors()
            .map(|folder| folder.join(Self::FILE_NAME))
            .find(|path| path.is_file())
    }

    pub fn load(path: &Path) -> Result<Vec<Target>, GenerationError> {
        let text = std::fs::read_to_string(path).map_err(|source| GenerationError::Io {
            path: path.to_owned(),
            source,
        })?;

        Self::parse(&text, path.parent().unwrap_or(Path::new("."))).map_err(|reason| {
            GenerationError::Config {
                path: path.to_owned(),
                reason,
            }
        })
    }

    pub fn parse(text: &str, base: &Path) -> Result<Vec<Target>, String> {
        let config: Self = toml::from_str(text).map_err(|error| error.to_string())?;

        config
            .targets
            .iter()
            .map(|target| target.resolve(base, &config.roots))
            .collect()
    }
}

impl TargetConfig {
    fn resolve(&self, base: &Path, roots: &[PathBuf]) -> Result<Target, String> {
        let mut target = Target::new(
            self.language.clone(),
            self.folders
                .iter()
                .map(|folder| base.join(folder))
                .collect(),
            base.join(&self.output),
        );

        target.roots = self
            .roots
            .as_deref()
            .unwrap_or(roots)
            .iter()
            .map(|root| base.join(root))
            .collect();
        target.codecs = CodecSet::parse(&self.codecs)?;
        target.major = self.major;
        target.role = self.role.as_deref().map(Target::parse_role).transpose()?;
        match &self.migrations {
            MigrationsConfig::Flag(enabled) => {
                target.migrations = *enabled;
                target.migration_mode = MigrationMode::Automatic;
            }
            MigrationsConfig::Mode(keyword) => match keyword.as_str() {
                "none" | "false" => {
                    target.migrations = false;
                    target.migration_mode = MigrationMode::Automatic;
                }
                other => {
                    target.migrations = true;
                    target.migration_mode = MigrationMode::parse(other)?;
                }
            },
        }

        target.migration_pairs = self
            .migration_pairs
            .iter()
            .map(|&[older, newer]| {
                if older == 0 || older >= newer {
                    return Err(format!(
                        "invalid migration pair `[{older}, {newer}]`: older major must be positive and less than newer major"
                    ));
                }

                Ok((older, newer))
            })
            .collect::<Result<_, _>>()?;
        target.options.clone_from(&self.options);

        Ok(target)
    }
}
