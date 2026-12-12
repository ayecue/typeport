use std::path::{Path, PathBuf};

use typedef_schema::{DefinitionHistory, MigrationResponseTable, Schema, SchemaLibrary};

struct Fixture {
    root: PathBuf,
    dependency: PathBuf,
    local: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let dependency = root.join("dependency");
        let local = root.join("local");

        let _ = std::fs::remove_dir_all(&root);

        std::fs::create_dir_all(&dependency).expect("the dependency folder");
        std::fs::create_dir_all(&local).expect("the local folder");
        std::fs::write(dependency.join("model.schema"), "struct B { value: u32 }\n")
            .expect("the dependency model");
        std::fs::write(
            local.join("model.schema"),
            "use dependency 1.0;\nstruct A { value: B }\n",
        )
        .expect("the local model");

        let fixture = Self {
            root,
            dependency,
            local,
        };

        fixture.commit(&fixture.dependency);
        fixture.lock(&fixture.dependency);
        fixture.commit(&fixture.local);
        fixture.lock(&fixture.local);

        fixture
    }

    fn commit(&self, folder: &Path) {
        let mut library = SchemaLibrary::new([self.root.clone()]);
        let mut history = DefinitionHistory::<Schema>::load(folder, &mut library)
            .expect("the definition history");

        history
            .commit(&MigrationResponseTable::default())
            .expect("the commit");
    }

    fn lock(&self, folder: &Path) {
        let mut library = SchemaLibrary::new([self.root.clone()]);
        let mut history = DefinitionHistory::<Schema>::load(folder, &mut library)
            .expect("the definition history");

        history.lock().expect("the lock");
    }

    fn load_local(&self) -> Result<(), String> {
        SchemaLibrary::new([self.root.clone()])
            .load::<Schema>(&self.local)
            .map(drop)
            .map_err(|error| error.to_string())
    }

    fn write_model(folder: &Path, source: &str) {
        std::fs::write(folder.join("model.schema"), source).expect("the model edit");
    }

    fn append_edit(folder: &Path) {
        let source = std::fs::read_to_string(folder.join("model.schema")).expect("the model");

        Self::write_model(folder, &(source + "// edited\n"));
    }
}

#[test]
fn should_require_commit_after_local_and_dependency_model_changes() {
    let fixture = Fixture::new("library-model-guard");

    Fixture::append_edit(&fixture.local);

    let error = fixture.load_local().expect_err("an edited model");

    assert!(error.contains("local"), "{error}");
    assert!(error.contains("typeport commit"), "{error}");

    fixture.commit(&fixture.local);
    fixture.load_local().expect("the local commit");
    Fixture::append_edit(&fixture.dependency);

    let error = fixture
        .load_local()
        .expect_err("an edited dependency model");

    assert!(error.contains("dependency"), "{error}");
    assert!(error.contains("typeport commit"), "{error}");

    fixture.commit(&fixture.dependency);
    fixture.load_local().expect("the dependency commit");

    let _ = std::fs::remove_dir_all(&fixture.root);
}

#[test]
fn should_accept_crlf_model_checkouts() {
    let fixture = Fixture::new("library-crlf-models");

    for folder in [&fixture.local, &fixture.dependency] {
        let source = std::fs::read_to_string(folder.join("model.schema")).expect("the model");

        Fixture::write_model(folder, &source.replace('\n', "\r\n"));
    }

    fixture.load_local().expect("CRLF normalization");

    let _ = std::fs::remove_dir_all(&fixture.root);
}
