use std::fmt::Display;

use duplex_protocol::{Definition, Protocol};
use typedef_schema::{Field, TypeKind};

pub const SHOP: &str = r#"
use core 1.0;

/// Orders between a shop and its customers.
protocol Shop = "shop" {
    /// The shop.
    provider Counter {
        /// Something to buy.
        message Order {
            item: string,
            count: u32,
            gift?: bool,
            note: string?,
        } -> Result<Receipt, OutOfStock>
        message Cancel {}
    }

    client Customer {
        message Confirm {
            flatten price: Price,
        } -> bool
    }
}

/// What an order cost.
union Receipt {
    Paid { total: f64, items: list<string> },
    Declined(string),
    Waiting,
}

enum OutOfStock {
    Sold,
    Delisted,
}

struct Price {
    amount: i64,
    taxed: bool,
}

enum Size {
    Small,
    /// Neither small nor large.
    Medium,
    Large,
}

struct Shelf {
    sizes: record<Size>,
    letters: list<char?>,
}
"#;

pub struct ProtocolFixture;

impl ProtocolFixture {
    pub fn parse(source: &str) -> Definition {
        Definition::parse(source)
            .unwrap_or_else(|error| panic!("the definition doesn't parse: {error}"))
    }

    pub fn expect_protocol(definition: &Definition) -> &Protocol {
        definition
            .protocol()
            .expect("the definition declares a protocol")
    }

    pub fn find_struct_fields<'d>(definition: &'d Definition, name: &str) -> &'d [Field] {
        let declaration = definition
            .schema()
            .find_declaration(name)
            .unwrap_or_else(|| panic!("the definition declares `{name}`"));

        match &declaration.kind {
            TypeKind::Struct { fields, .. } => fields,
            kind => panic!("`{name}` is a struct, not {kind:?}"),
        }
    }

    pub fn build_source(body: &str, types: &str) -> String {
        format!("use core 1.0; protocol P = \"p\" {{ {body} }}\n{types}")
    }

    pub fn build_position_source(body: &str) -> String {
        Self::build_source(
            &format!("provider D {{ message Position {body} }} client C {{}}"),
            "",
        )
    }

    pub fn expect_error_message<T>(result: Result<T, impl Display>) -> String {
        match result {
            Ok(_) => panic!("the source is accepted instead of rejected"),
            Err(error) => error.to_string(),
        }
    }
}
