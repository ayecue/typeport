use std::path::Path;

use duplex_test_support::generation::OutputFolder;
use typecast_termbase_greyscript::{GreyScriptCodec, UnsupportedItem};
use typecast_termbase_layout::TermbaseLayout;
use typedef_schema::{Schema, VersionHistory};

pub struct GeneratorFixture;

impl GeneratorFixture {
    pub fn load_fixture(name: &str) -> VersionHistory<Schema> {
        let folder = Path::new(env!("TYPEPORT_TESTS"))
            .join("typecast/fixtures")
            .join(name);

        VersionHistory::<Schema>::load(&folder).expect("the fixture loads")
    }

    pub fn generate(
        name: &str,
        minor: Option<u16>,
        encoders: &[&str],
        decoders: &[&str],
    ) -> Result<String, UnsupportedItem> {
        let history = Self::load_fixture(name);
        let version = history.latest().expect("a version");
        let layout = TermbaseLayout::new(&version.definition, &version.additions)
            .expect("the fixture has a termbase layout");

        GreyScriptCodec::new(&layout, minor.unwrap_or(version.version.minor))
            .generate(encoders, decoders)
    }

    pub fn create_output_folder() -> OutputFolder {
        OutputFolder::create_greyscript(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
            "typecast-termbase-greyscript",
        )
    }
}
