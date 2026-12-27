use duplex_protocol::Symbol;

use crate::names::SymbolIdent;

#[test]
fn should_convert_declaration_symbols_to_pascal_and_snake_idents() {
    for (source, pascal, snake) in [
        ("OrderItem", "OrderItem", "order_item"),
        ("AddTerms", "AddTerms", "add_terms"),
        ("User", "User", "user"),
    ] {
        let symbol = Symbol::Declaration(source);

        assert_eq!(symbol.to_pascal_ident().to_string(), pascal);
        assert_eq!(symbol.to_snake_ident().to_string(), snake);
    }
}
