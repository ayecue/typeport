pub mod plans;

use typecast_binary_layout::{BinaryLayout, Bit, FieldsPlan, TypeContent};
use typedef_schema::{AdditionTable, Schema};

pub static ADDITIONS: AdditionTable = AdditionTable::EMPTY;

pub const fn create_bit(unit: usize, mask: u16) -> Bit {
    Bit { unit, mask }
}

pub fn parse_schema(source: &str) -> Schema {
    Schema::parse(source).expect("the test schema is accepted")
}

pub fn create_layout(schema: &Schema) -> BinaryLayout<'_> {
    BinaryLayout::new(schema, &ADDITIONS)
}

pub fn find_struct_fields_plan<'s>(
    layout: &'s BinaryLayout<'s>,
    index: usize,
) -> &'s FieldsPlan<'s> {
    match &layout.types()[index].content {
        TypeContent::Struct(fields) => fields,
        content => panic!("a struct, not {content:?}"),
    }
}
