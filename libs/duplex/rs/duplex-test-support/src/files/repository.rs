use std::path::Path;

/// Fixture paths come from the repository's `.cargo/config.toml`; packaged crates do not include the fixtures.
pub(crate) struct Repository;

impl Repository {
    pub(crate) fn resolve_tests() -> &'static Path {
        Self::resolve("TYPEPORT_TESTS", option_env!("TYPEPORT_TESTS"))
    }

    pub(crate) fn resolve_duplex() -> &'static Path {
        Self::resolve("DUPLEX", option_env!("DUPLEX"))
    }

    pub(crate) fn resolve_duplex_ts() -> &'static Path {
        Self::resolve("DUPLEX_TS", option_env!("DUPLEX_TS"))
    }

    fn resolve(variable: &str, configured_path: Option<&'static str>) -> &'static Path {
        Path::new(configured_path.unwrap_or_else(|| {
            panic!(
                "`{variable}` is unset at compile time: the typeport repository's .cargo/config.toml sets it, and the \
                 fixture files are part of the repository"
            )
        }))
    }
}
