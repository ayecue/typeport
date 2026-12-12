use std::collections::BTreeMap;

use serde::Deserialize;
use typeport_generator_core::{FolderName, ModuleName, ProtocolModule};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TsOptions {
    /// The file stem of the generated major's module; `{name}` is the module's name.
    pub file: String,
    /// The file stem of an older major's module; `{major}` is its major.
    pub older_file: String,
    pub suffix: String,
    /// The extension of sibling module specifiers: `.js` for Node's resolution, empty for bundlers.
    pub extension: String,
    /// The module specifier of a runtime package, by package name.
    pub packages: BTreeMap<String, String>,
}

impl Default for TsOptions {
    fn default() -> Self {
        Self {
            file: "{name}".to_owned(),
            older_file: "{name}.v{major}".to_owned(),
            suffix: String::new(),
            extension: ".js".to_owned(),
            packages: BTreeMap::new(),
        }
    }
}

impl TsOptions {
    #[must_use]
    pub fn with_package(mut self, package: &str, specifier: &str) -> Self {
        self.packages
            .insert(package.to_owned(), specifier.to_owned());

        self
    }

    #[must_use]
    pub fn with_suffix(mut self, suffix: &str) -> Self {
        suffix.clone_into(&mut self.suffix);

        self
    }

    #[must_use]
    pub fn resolve_package<'p>(&'p self, package: &'p str) -> &'p str {
        self.packages.get(package).map_or(package, String::as_str)
    }

    pub(crate) fn create_stem(&self, module: &ModuleName) -> String {
        match module.major {
            None => module.name.fill(&self.file),
            Some(major) => module
                .name
                .fill(&self.older_file)
                .replace("{major}", &major.to_string()),
        }
    }

    pub(crate) fn create_role_stem(&self, module: &ProtocolModule<'_>) -> String {
        format!(
            "{}.{}",
            self.create_stem(&module.module),
            module.role.keyword()
        )
    }

    pub(crate) fn create_file_name(&self, stem: &str) -> String {
        format!("{stem}{}.ts", self.suffix)
    }

    pub(crate) fn create_specifier(&self, stem: &str) -> String {
        format!("./{stem}{}{}", self.suffix, self.extension)
    }

    pub(crate) fn create_import_specifier(&self, name: &FolderName) -> String {
        self.create_specifier(&self.create_stem(&ModuleName {
            name: name.clone(),
            major: None,
        }))
    }
}
