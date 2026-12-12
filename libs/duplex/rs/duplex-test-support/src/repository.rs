use std::path::Path;

/// The folders of the typeport repository that its `.cargo/config.toml` names. The fixture files are part of the
/// repository, not of this crate's package, so the helpers that read them work only inside the repository.
pub(crate) struct Repository;

impl Repository {
    pub(crate) fn resolve_duplex() -> &'static Path {
        Self::resolve("DUPLEX", option_env!("DUPLEX"))
    }

    pub(crate) fn resolve_duplex_ts() -> &'static Path {
        Self::resolve("DUPLEX_TS", option_env!("DUPLEX_TS"))
    }

    fn resolve(variable: &str, value: Option<&'static str>) -> &'static Path {
        Path::new(value.unwrap_or_else(|| {
            panic!(
                "`{variable}` is unset at compile time: the typeport repository's .cargo/config.toml sets it, and the \
                 fixture files are part of the repository"
            )
        }))
    }
}
