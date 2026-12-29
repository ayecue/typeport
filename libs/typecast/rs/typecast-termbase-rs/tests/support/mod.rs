use typecast_termbase_layout::TermbaseLayout;
use typecast_termbase_rs::TermbaseCodec;
use typedef_rs::{RuntimeImportTable, RustCodec, RustTypeMapper};
use typedef_schema::{AdditionTable, Schema};
use typedef_test_support::RustSource;

pub struct Support;

impl Support {
    pub fn render_type(schema: &Schema, additions: &AdditionTable, name: &str) -> String {
        let layout = TermbaseLayout::new(schema, additions).expect("the layout builds");
        let runtime = RuntimeImportTable::new();
        let mapper = RustTypeMapper::new(schema, None, &runtime);
        let codec = TermbaseCodec::new(&layout, &mapper);
        let declaration = schema.find_declaration(name).expect("declaration exists");

        RustSource::compact(&codec.generate_type_items(declaration))
    }
}
