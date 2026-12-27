use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use duplex_protocol::Definition;
use typedef_schema::{MinorVersionTable, VersionHistory};

use crate::files::Repository;

pub struct DefinitionFixture;

impl DefinitionFixture {
    #[must_use]
    pub fn resolve_path(name: &str) -> PathBuf {
        Repository::resolve_tests()
            .join("duplex/fixtures")
            .join(name)
    }

    #[must_use]
    pub fn load_versions(folder: impl AsRef<Path>) -> VersionHistory<Definition> {
        let folder = folder.as_ref();

        VersionHistory::<Definition>::load(folder)
            .unwrap_or_else(|error| panic!("{}: the versions load: {error}", folder.display()))
    }

    #[must_use]
    pub fn load_major(name: &str, major: u16) -> MinorVersionTable<'static, Definition> {
        Self::load_major_from(Self::resolve_path(name), major)
    }

    #[must_use]
    pub fn load_major_from(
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
                .or_insert_with(|| Box::leak(Box::new(Self::load_versions(definition))))
        });

        versions
            .find_major(major)
            .unwrap_or_else(|| panic!("{}: major {major} is defined", definition.display()))
    }
}
