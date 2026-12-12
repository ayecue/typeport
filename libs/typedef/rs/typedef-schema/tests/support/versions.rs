use std::path::PathBuf;

use typedef_schema::{Schema, SchemaLibrary};
use typedef_test_support::HistoryRecorder;

pub const SETTINGS_1_0: &str = "enum Level { Warning, Error }\nstruct Settings { name: string, level?: Level }\nstruct Unused {}";
pub const SETTINGS_1_1: &str = "enum Level { Warning, Error, Fatal }\nstruct Settings { name: string, level?: Level, limit: u32 = 10 }\nstruct Unused {}\nstruct Extra {}";

pub const LEVEL: (&str, &str, &str) = (
    "level",
    "1.0",
    "enum Level { Warning, Error }\nconst MAX: u32 = 5;\nstruct Limit { level: Level = Warning }",
);

pub fn describe_error<T>(result: Result<T, impl ToString>) -> String {
    result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

pub struct SchemaRoot {
    pub path: PathBuf,
}

impl SchemaRoot {
    pub fn new(name: &str, schemas: &[(&str, &str, &str)]) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let mut order: Vec<&str> = Vec::new();

        let _ = std::fs::remove_dir_all(&path);

        for (schema, ..) in schemas {
            if !order.contains(schema) {
                order.push(schema);
            }
        }

        let root = Self { path };
        let mut library = root.library();

        for schema in order {
            let models: Vec<(&str, &str)> = schemas
                .iter()
                .filter(|(name, ..)| name == &schema)
                .map(|(_, version, source)| (*version, *source))
                .collect();

            HistoryRecorder::new(&mut library)
                .with_manual_migrations()
                .record::<Schema>(&root.path.join(schema), &models);
        }

        root
    }

    pub fn library(&self) -> SchemaLibrary {
        SchemaLibrary::new([self.path.clone()])
    }

    pub fn write_model(&self, schema: &str, source: &str) {
        let folder = self.path.join(schema);

        std::fs::create_dir_all(&folder).expect("the schema folder to be created");
        std::fs::write(folder.join("model.schema"), source).expect("the model to be written");
    }
}

impl Drop for SchemaRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
