use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum GenerationError {
    #[error("{0}")]
    Definition(String),
    #[error("{path}: {reason}")]
    Config { path: PathBuf, reason: String },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("unknown language `{name}`; the languages are {}", .languages.join(", "))]
    UnknownLanguage {
        name: String,
        languages: Vec<String>,
    },
    #[error("the `{language}` generator {reason}")]
    LanguageLimit { language: String, reason: String },
    #[error("no `typeport.toml` in {0} or a folder above it; pass a language and folders instead")]
    MissingConfig(PathBuf),
    #[error(transparent)]
    Generator(Box<dyn std::error::Error + Send + Sync>),
}

impl GenerationError {
    pub fn reject_folder(folder: &Path, reason: impl std::fmt::Display) -> Self {
        Self::Definition(format!("{}: {reason}", folder.display()))
    }

    pub fn from_generator_error(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Generator(Box::new(error))
    }

    pub fn reject_by_language(language: &str, reason: impl Into<String>) -> Self {
        Self::LanguageLimit {
            language: language.to_owned(),
            reason: reason.into(),
        }
    }
}
