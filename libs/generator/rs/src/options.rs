use serde::Deserialize;
use syn::Path;
use typedef_rs::ImportModuleTable;
use typeport_generator_core::{FolderName, GenerationError, ModuleName, ProtocolModule};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RsOptions {
    /// The module path of an imported schema; `{snake}` is its name in `snake_case`.
    pub modules: String,
    /// The path of `duplex_core` in protocol bindings, when the crate renames or re-exports it.
    pub core: Option<String>,
    /// The crate or re-export used for drivers and runtime errors.
    pub transport: Option<String>,
    /// The crate or re-export used for exchanges and handlers.
    pub channel: Option<String>,
    /// The crate or re-export used for generated client routers and version checks.
    pub client: Option<String>,
    /// The crate or re-export used for provider routers, migrations and version checks.
    pub provider: Option<String>,
}

impl Default for RsOptions {
    fn default() -> Self {
        Self {
            modules: "super::{snake}".to_owned(),
            core: None,
            transport: None,
            channel: None,
            client: None,
            provider: None,
        }
    }
}

impl RsOptions {
    pub(crate) fn create_stem(module: &ModuleName) -> String {
        match module.major {
            None => module.name.to_snake(),
            Some(major) => format!("{}_v{major}", module.name.to_snake()),
        }
    }

    pub(crate) fn create_role_stem(module: &ProtocolModule<'_>) -> String {
        format!(
            "{}_{}",
            Self::create_stem(&module.module),
            module.role.keyword()
        )
    }

    pub(crate) fn create_imports(
        &self,
        imports: &[FolderName],
    ) -> Result<ImportModuleTable, GenerationError> {
        let modules = imports
            .iter()
            .map(|name| {
                Self::parse_path(&name.fill(&self.modules)).map(|path| (name.to_snake(), path))
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ImportModuleTable::new(modules))
    }

    pub(crate) fn parse_runtime(path: Option<&str>) -> Result<Option<Path>, GenerationError> {
        path.map(Self::parse_path).transpose()
    }

    pub(crate) fn parse_path(path: &str) -> Result<Path, GenerationError> {
        syn::parse_str(path).map_err(|error| {
            GenerationError::Definition(format!("the Rust path `{path}`: {error}"))
        })
    }
}
