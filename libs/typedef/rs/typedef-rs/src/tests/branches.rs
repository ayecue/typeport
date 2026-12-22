use proc_macro2::TokenStream;
use quote::{ToTokens, quote};
use typedef_schema::Value;

use super::{ElseBranch, MatchBranchTable};

#[test]
fn should_join_the_patterns_of_branches_with_the_same_expression() {
    let branches: MatchBranchTable = [
        (quote!(Self::Pending), quote!(0)),
        (quote!(Self::Final), quote!(1)),
        (quote!(Self::Active), quote!(0)),
    ]
    .into_iter()
    .collect();

    assert_eq!(
        branches.to_token_stream().to_string(),
        quote!(Self::Pending | Self::Active => 0, Self::Final => 1,).to_string()
    );
}

#[test]
fn should_continue_an_if_as_else_if() {
    let condition = quote!(if is_wide { 2 } else { 1 });
    let value = quote!(1);
    let (else_condition, else_value) = (ElseBranch(&condition), ElseBranch(&value));

    assert_eq!(
        quote!(if minor { 0 } #else_condition).to_string(),
        quote!(if minor {
            0
        } else if is_wide {
            2
        } else {
            1
        })
        .to_string()
    );
    assert_eq!(
        quote!(if minor { 0 } #else_value).to_string(),
        quote!(if minor { 0 } else { 1 }).to_string()
    );
}

#[test]
fn should_map_a_bool_with_an_if_or_the_expression_both_values_have() {
    let map = |on_false: TokenStream, on_true: TokenStream| {
        MatchBranchTable::generate_map(
            &quote!(is_wide),
            [
                (Value::Bool(false), quote!(false), on_false),
                (Value::Bool(true), quote!(true), on_true),
            ],
        )
        .to_string()
    };

    assert_eq!(
        map(quote!(1), quote!(2)),
        quote!(if is_wide { 2 } else { 1 }).to_string()
    );
    assert_eq!(map(quote!(1), quote!(1)), quote!(1).to_string());
}
