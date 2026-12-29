use std::collections::BTreeMap;

use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, quote};
use typedef_schema::Value;

/// The branches of a `match` whose patterns don't overlap and bind no variables, so that branches with the same
/// expression become one branch, at the position of the first, as `clippy::match_same_arms` requires.
#[derive(Default)]
pub struct MatchBranchTable {
    branches: Vec<(Vec<TokenStream>, TokenStream)>,
    by_expression: BTreeMap<String, usize>,
}

impl MatchBranchTable {
    pub fn add(&mut self, pattern: TokenStream, expression: TokenStream) {
        let key = expression.to_string();

        let index = self.by_expression.entry(key).or_insert_with(|| {
            self.branches.push((Vec::new(), expression));

            self.branches.len() - 1
        });

        self.branches[*index].0.push(pattern);
    }

    /// A `match` on `binding` from its values to expressions, or an `if` when it is a `bool`, as
    /// `clippy::match_bool` requires, or the expression alone when both values of a `bool` have it, as
    /// `clippy::if_same_then_else` requires.
    pub fn generate_map(
        binding: &impl ToTokens,
        branches: impl IntoIterator<Item = (Value, TokenStream, TokenStream)>,
    ) -> TokenStream {
        let mut table = Self::default();
        let mut by_flag = [None, None];

        for (value, pattern, expression) in branches {
            if let Value::Bool(flag) = value {
                by_flag[usize::from(flag)] = Some(expression.clone());
            }

            table.add(pattern, expression);
        }

        match by_flag {
            [Some(otherwise), Some(then)] if then.to_string() == otherwise.to_string() => then,
            [Some(otherwise), Some(then)] => quote!(if #binding { #then } else { #otherwise }),
            _ => quote!(match #binding { #table }),
        }
    }
}

impl FromIterator<(TokenStream, TokenStream)> for MatchBranchTable {
    fn from_iter<I: IntoIterator<Item = (TokenStream, TokenStream)>>(branches: I) -> Self {
        let mut table = Self::default();

        for (pattern, expression) in branches {
            table.add(pattern, expression);
        }

        table
    }
}

impl ToTokens for MatchBranchTable {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        for (patterns, expression) in &self.branches {
            tokens.extend(quote!(#(#patterns)|* => #expression,));
        }
    }
}

/// The `else` of an `if` whose expression may itself be an `if`, which it continues as `else if` instead of nesting,
/// as `clippy::collapsible_else_if` requires.
pub struct ElseBranch<'a>(pub &'a TokenStream);

impl ToTokens for ElseBranch<'_> {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        let expression = self.0;
        let is_if = matches!(
            expression.clone().into_iter().next(),
            Some(TokenTree::Ident(ident)) if ident == "if"
        );

        if is_if {
            tokens.extend(quote!(else #expression));
        } else {
            tokens.extend(quote!(else { #expression }));
        }
    }
}

#[cfg(test)]
#[path = "tests/branches.rs"]
mod tests;
