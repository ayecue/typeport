use typedef_schema::AdditionTable;

pub static ADDITIONS: AdditionTable = AdditionTable::EMPTY;

pub struct Support;

impl Support {
    pub fn path(source: &str) -> syn::Path {
        syn::parse_str(source).expect("a valid Rust path")
    }
}
