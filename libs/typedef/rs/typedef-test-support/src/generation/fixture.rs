use std::path::{Path, PathBuf};

use typedef_schema::{EntryKind, Rename, Schema, VersionHistory, VersionMigration};

/// `Account.login` was `user_name`, so JSON readers also accept `userName`.
pub const DECLARATION_RENAMES: &[(EntryKind, &str, &str)] =
    &[(EntryKind::FIELD, "Account.login", "user_name")];

pub struct GeneratedFixture {
    source: PathBuf,
    output: PathBuf,
    update_variable: &'static str,
    package: &'static str,
}

impl GeneratedFixture {
    /// Reads `tests/typedef/fixtures/{name}.schema`. Output paths are relative to `libs/typedef`.
    /// Setting the environment variable named by `update_variable` enables updates. `package` identifies the test target in the update command.
    #[must_use]
    pub fn new(
        name: &str,
        output: &str,
        update_variable: &'static str,
        package: &'static str,
    ) -> Self {
        let typedef_root = Path::new(env!("TYPEDEF"));

        Self {
            source: Path::new(env!("TYPEPORT_TESTS"))
                .join("typedef/fixtures")
                .join(format!("{name}.schema")),
            output: typedef_root.join(output),
            update_variable,
            package,
        }
    }

    /// Uses `output` as supplied. Override the default fixture source with `with_source`.
    #[must_use]
    pub fn with_path(
        name: &str,
        output: PathBuf,
        update_variable: &'static str,
        package: &'static str,
    ) -> Self {
        Self {
            output,
            ..Self::new(name, "", update_variable, package)
        }
    }

    #[must_use]
    pub fn with_source(self, source: PathBuf) -> Self {
        Self { source, ..self }
    }

    #[must_use]
    pub fn read_major(folder: &str, major: u16) -> Schema {
        let versions = VersionHistory::<Schema>::load(
            &Path::new(env!("TYPEPORT_TESTS"))
                .join("typedef/fixtures")
                .join(folder),
        )
        .expect("the fixture folder loads");

        versions
            .find_major(major)
            .expect("the fixture folder has the major")
            .latest()
            .definition
            .clone()
    }

    /// How values of the major before `major` convert to and from it.
    #[must_use]
    pub fn read_migration(folder: &str, major: u16) -> VersionMigration {
        VersionHistory::<Schema>::load(
            &Path::new(env!("TYPEPORT_TESTS"))
                .join("typedef/fixtures")
                .join(folder),
        )
        .expect("the fixture folder loads")
        .find_migration(major)
        .expect("the fixture folder has the major's migration")
        .clone()
    }

    #[must_use]
    pub fn read_source(&self) -> String {
        std::fs::read_to_string(&self.source).expect("the fixture is read")
    }

    /// The fixture's schema with the previous names a later major's migration gives its renamed items.
    #[must_use]
    pub fn read_schema(&self, renames: &[(EntryKind, &str, &str)]) -> Schema {
        let mut schema = Schema::parse(&self.read_source()).expect("the fixture parses");
        let rules = VersionMigration {
            renames: renames
                .iter()
                .map(|(kind, path, previous_name)| Rename {
                    kind: *kind,
                    path: (*path).to_owned(),
                    previous_name: (*previous_name).to_owned(),
                })
                .collect(),
            ..VersionMigration::default()
        };

        rules
            .apply_renames(&mut schema)
            .expect("the renames name items of the fixture");

        schema
    }

    pub fn assert_up_to_date(&self, contents: &str) {
        if std::env::var_os(self.update_variable).is_some() {
            std::fs::write(&self.output, contents).expect("the generated file is written");
        }

        let matches = match std::fs::read_to_string(&self.output) {
            Ok(current) => current == contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => panic!("{}: {error}", self.output.display()),
        };

        assert!(
            matches,
            "{} is out of date; run `{}=1 cargo nextest run -p {}`",
            self.output.display(),
            self.update_variable,
            self.package
        );
    }
}
