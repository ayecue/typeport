use std::path::PathBuf;

use typedef_schema::{DefinitionHistory, Schema, SchemaLibrary};

pub const ANIMAL_1_0: &str =
    "/// An animal.\nstruct Animal {\n    name: string,\n    age: u8,\n}\n";
pub const ANIMAL_1_1: &str =
    "/// An animal.\nstruct Animal {\n    name: string,\n    age: u8,\n    weight?: u16,\n}\n";
pub const ANIMAL_1_1_HEIGHT: &str = "struct Animal {\n    name: string,\n    age: u8,\n    weight?: u16,\n    height: u16 = 10,\n}\n";
pub const ANIMAL_2_0: &str = "struct Animal {\n    name: string,\n    weight?: u16,\n}\n";

pub const CONST_TAG_1_0: &str =
    "const tag id: u32 on struct;\ntag hint: string on struct;\n@id(1) struct A {}\n";
pub const CONST_TAG_HINT: &str =
    "const tag id: u32 on struct;\ntag hint: string on struct;\n@id(1) @hint(\"a\") struct A {}\n";
pub const CONST_TAG_ID: &str =
    "const tag id: u32 on struct;\ntag hint: string on struct;\n@id(2) struct A {}\n";

pub const DECIMAL_TAG_1_0: &str = "struct Decimal { units: u32, per: u32 = 1 }\nconst tag decimal: Decimal on field;\nstruct A { @decimal(units = 256, per = 360) angle: i32, @decimal(units = 256) x: i32 }\n";
pub const DECIMAL_TAG_PER: &str = "struct Decimal { units: u32, per: u32 = 1 }\nconst tag decimal: Decimal on field;\nstruct A { @decimal(units = 256, per = 90) angle: i32, @decimal(units = 256) x: i32 }\n";

pub struct ModelFolder {
    pub path: PathBuf,
}

impl ModelFolder {
    pub fn new(name: &str, model: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("history")
            .join(name);

        let _ = std::fs::remove_dir_all(&path);

        std::fs::create_dir_all(&path).expect("the definition folder to be created");

        let folder = Self { path };

        folder.write_model(model);

        folder
    }

    pub fn write_model(&self, model: &str) {
        std::fs::write(self.path.join("model.schema"), model).expect("the model to be written");
    }

    pub fn load(&self) -> DefinitionHistory<Schema> {
        DefinitionHistory::load(&self.path, &mut SchemaLibrary::default())
            .expect("the history to load")
    }
}

impl Drop for ModelFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
