use std::path::{Path, PathBuf};

use typedef_schema::{DefinitionHistory, MigrationResponseTable, Schema, SchemaLibrary};

pub struct Fixture {
    pub root: PathBuf,
    pub dependency: PathBuf,
    pub local: PathBuf,
}

impl Fixture {
    pub fn new(name: &str) -> Self {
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

    pub fn commit(&self, folder: &Path) {
        let mut library = SchemaLibrary::new([self.root.clone()]);
        let mut history = DefinitionHistory::<Schema>::load(folder, &mut library)
            .expect("the definition history");

        history
            .commit(&MigrationResponseTable::default())
            .expect("the commit");
    }

    pub fn lock(&self, folder: &Path) {
        let mut library = SchemaLibrary::new([self.root.clone()]);
        let mut history = DefinitionHistory::<Schema>::load(folder, &mut library)
            .expect("the definition history");

        history.lock().expect("the lock");
    }

    pub fn load_local(&self) -> Result<(), String> {
        SchemaLibrary::new([self.root.clone()])
            .load::<Schema>(&self.local)
            .map(drop)
            .map_err(|error| error.to_string())
    }

    pub fn write_model(folder: &Path, source: &str) {
        std::fs::write(folder.join("model.schema"), source).expect("the model edit");
    }

    pub fn append_edit(folder: &Path) {
        let source = std::fs::read_to_string(folder.join("model.schema")).expect("the model");

        Self::write_model(folder, &(source + "// edited\n"));
    }
}
