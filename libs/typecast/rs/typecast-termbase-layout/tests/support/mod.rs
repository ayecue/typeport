use typecast_termbase_layout::TermbaseLayout;
use typedef_schema::{AdditionTable, Schema};
use typedef_test_support::SchemaFixture;

static ADDITIONS: AdditionTable = AdditionTable::EMPTY;

pub const UNIT_LIST: &str = "const tag unit_list on field;\n";

pub struct TermbaseFixture;

impl TermbaseFixture {
    pub fn create_layout(schema: &Schema) -> TermbaseLayout<'_> {
        TermbaseLayout::new(schema, &ADDITIONS).expect("a termbase schema")
    }

    pub fn find_error(source: &str) -> String {
        TermbaseLayout::new(&SchemaFixture::parse(source), &ADDITIONS)
            .expect_err("the schema has an item termbase rejects")
            .to_string()
    }
}
