use std::path::{Path, PathBuf};

use duplex_test_support::generation::OutputFolder;
use typeport_generator_core::{CodecSet, GeneratorRegistry, Target};
use typeport_generator_greyscript::GreyScriptGenerator;

pub const SCHEMA: &str = "const tag drawing on variant;

union Command {
    Clear,
    @drawing Line { x: i32, y: i32 },
    Commit,
    @drawing Fill { color: u32 },
}
";

pub struct GeneratorFixture;

impl GeneratorFixture {
    pub fn find_fixture(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join(path)
    }

    pub fn create_target(folder: &str) -> Target {
        let mut target = Target::new(
            "greyscript",
            vec![Self::find_fixture(folder)],
            PathBuf::from("out"),
        );

        target.codecs = CodecSet::new(["termbase"]);

        target
    }

    pub fn generate(target: &Target) -> Result<Vec<(String, String)>, String> {
        GeneratorRegistry::default()
            .with_language(GreyScriptGenerator)
            .generate(target)
            .map(|files| {
                files
                    .into_iter()
                    .map(|file| (file.display_path(&target.output), file.text))
                    .collect()
            })
            .map_err(|error| error.to_string())
    }

    pub fn create_output_folder() -> OutputFolder {
        OutputFolder::create_greyscript(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            "typeport-generator-greyscript",
        )
    }
}
