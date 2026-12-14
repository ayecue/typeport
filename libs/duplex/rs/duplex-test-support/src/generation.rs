use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};

pub use duplex_protocol::Definition;
use typedef_schema::{MinorVersionTable, VersionHistory};

use crate::repository::Repository;

#[must_use]
pub fn load_versions(folder: impl AsRef<Path>) -> VersionHistory<Definition> {
    let folder = folder.as_ref();

    VersionHistory::<Definition>::load(folder)
        .unwrap_or_else(|error| panic!("{}: the versions load: {error}", folder.display()))
}

#[must_use]
pub fn load_major(
    definition: impl AsRef<Path>,
    major: u16,
) -> MinorVersionTable<'static, Definition> {
    thread_local! {
        static HISTORY_CACHE: RefCell<HashMap<PathBuf, &'static VersionHistory<Definition>>> = RefCell::default();
    }

    let definition = definition.as_ref();
    let versions = HISTORY_CACHE.with(|histories| {
        *histories
            .borrow_mut()
            .entry(definition.to_owned())
            .or_insert_with(|| Box::leak(Box::new(load_versions(definition))))
    });

    versions
        .find_major(major)
        .unwrap_or_else(|| panic!("{}: major {major} is defined", definition.display()))
}

#[derive(Clone, Copy)]
enum Language {
    TypeScript,
    CSharp,
    Rust,
    GreyScript,
}

impl Language {
    fn variable(self) -> &'static str {
        match self {
            Self::TypeScript => "UPDATE_TS",
            Self::CSharp => "UPDATE_CS",
            Self::Rust => "UPDATE_RS",
            Self::GreyScript => "UPDATE_GREYSCRIPT",
        }
    }
}

pub struct OutputFolder {
    language: Language,
    folder: PathBuf,
    package: &'static str,
}

impl OutputFolder {
    #[must_use]
    pub fn create_typescript(folder: impl Into<PathBuf>, package: &'static str) -> Self {
        Self {
            language: Language::TypeScript,
            folder: folder.into(),
            package,
        }
    }

    #[must_use]
    pub fn create_typescript_package(package: &'static str, folder: &str) -> Self {
        Self::create_typescript(
            Repository::resolve_duplex_ts().join(package).join(folder),
            package,
        )
    }

    #[must_use]
    pub fn create_csharp(folder: impl Into<PathBuf>, package: &'static str) -> Self {
        Self {
            language: Language::CSharp,
            folder: folder.into(),
            package,
        }
    }

    #[must_use]
    pub fn create_greyscript(folder: impl Into<PathBuf>, package: &'static str) -> Self {
        Self {
            language: Language::GreyScript,
            folder: folder.into(),
            package,
        }
    }

    /// `folder` is relative to `libs/duplex/rs/<package>`.
    #[must_use]
    pub fn create_rust(package: &'static str, folder: &str) -> Self {
        Self {
            language: Language::Rust,
            folder: Repository::resolve_duplex()
                .join("rs")
                .join(package)
                .join(folder),
            package,
        }
    }

    #[must_use]
    pub fn create_rust_fixtures() -> Self {
        Self {
            language: Language::Rust,
            folder: Repository::resolve_duplex().join("rs/duplex-test-support/src/fixtures"),
            package: "duplex-core",
        }
    }

    pub fn assert_up_to_date(&self, file: impl AsRef<Path>, text: impl Display) {
        let path = self.folder.join(file);
        let text = text.to_string();
        let variable = self.language.variable();

        if std::env::var_os(variable).is_some() {
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder).expect("the generated file's folder is created");
            }

            std::fs::write(&path, &text).expect("the generated file is written");
        }

        let on_disk_text = std::fs::read_to_string(&path).unwrap_or_default();

        assert!(
            on_disk_text == text,
            "{} is out of date; run `{variable}=1 cargo test -p {}`",
            path.display(),
            self.package
        );
    }
}
