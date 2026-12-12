use std::path::PathBuf;

use typecast_termbase_layout::{LayoutError, TermbaseLayout};
use typedef_schema::{AdditionTable, Schema, SchemaLibrary, VersionHistory};
use typedef_test_support::HistoryRecorder;

static ADDITIONS: AdditionTable = AdditionTable::EMPTY;

pub const UNIT_LIST: &str = "const tag unit_list on field;\n";

pub fn parse_schema(source: &str) -> Schema {
    Schema::parse(source).expect("the test schema is accepted")
}

pub fn create_layout(schema: &Schema) -> Result<TermbaseLayout<'_>, LayoutError> {
    TermbaseLayout::new(schema, &ADDITIONS)
}

pub fn find_error(source: &str) -> String {
    create_layout(&parse_schema(source))
        .expect_err("the schema has an item termbase rejects")
        .to_string()
}

pub fn record_history(name: &str, versions: &[(&str, &str)]) -> VersionHistory<Schema> {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let folder = root.join("schema");
    let _ = std::fs::remove_dir_all(&root);

    HistoryRecorder::new(&mut SchemaLibrary::new([root.clone()]))
        .record::<Schema>(&folder, versions);

    let history = VersionHistory::load(&folder).expect("the recorded history loads");
    let _ = std::fs::remove_dir_all(&root);

    history
}
