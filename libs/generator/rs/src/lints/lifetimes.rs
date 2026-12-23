use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::ToTokens;
use syn::visit_mut::VisitMut;
use syn::{GenericParam, ItemImpl, Lifetime};

/// Writes `'_` for an impl's lifetime that its header names once and nothing else names, as
/// `clippy::elidable_lifetime_names` requires: `impl<'a> Metadata for Log<'a>` becomes `impl Metadata for Log<'_>`.
pub(crate) struct LifetimeElision;

impl LifetimeElision {
    fn count_uses(tokens: TokenStream, name: &Ident) -> usize {
        let mut count = 0;
        let mut after_apostrophe = false;

        for token in tokens {
            match token {
                TokenTree::Punct(punct) => {
                    after_apostrophe = punct.as_char() == '\'';

                    continue;
                }
                TokenTree::Ident(ident) if after_apostrophe && ident == *name => count += 1,
                TokenTree::Group(group) => count += Self::count_uses(group.stream(), name),
                _ => {}
            }

            after_apostrophe = false;
        }

        count
    }

    fn is_elidable(item: &ItemImpl, name: &Ident) -> bool {
        let header_uses = Self::count_uses(item.self_ty.to_token_stream(), name)
            + item.trait_.as_ref().map_or(0, |(_, path, _)| {
                Self::count_uses(path.to_token_stream(), name)
            });

        header_uses == 1 && Self::count_uses(item.to_token_stream(), name) == 2
    }

    fn elide(item: &mut ItemImpl) {
        let elidable: Vec<Ident> = item
            .generics
            .params
            .iter()
            .filter_map(|param| match param {
                GenericParam::Lifetime(param)
                    if param.bounds.is_empty()
                        && param.attrs.is_empty()
                        && Self::is_elidable(item, &param.lifetime.ident) =>
                {
                    Some(param.lifetime.ident.clone())
                }
                _ => None,
            })
            .collect();

        if elidable.is_empty() {
            return;
        }

        item.generics.params = std::mem::take(&mut item.generics.params)
            .into_iter()
            .filter(|param| {
                !matches!(param, GenericParam::Lifetime(param) if elidable.contains(&param.lifetime.ident))
            })
            .collect();

        if item.generics.params.is_empty() {
            item.generics.lt_token = None;
            item.generics.gt_token = None;
        }

        let mut anonymous = AnonymousLifetime(&elidable);

        anonymous.visit_type_mut(&mut item.self_ty);
        if let Some((_, path, _)) = &mut item.trait_ {
            anonymous.visit_path_mut(path);
        }
    }
}

impl VisitMut for LifetimeElision {
    fn visit_item_impl_mut(&mut self, item: &mut ItemImpl) {
        Self::elide(item);
        syn::visit_mut::visit_item_impl_mut(self, item);
    }
}

struct AnonymousLifetime<'a>(&'a [Ident]);

impl VisitMut for AnonymousLifetime<'_> {
    fn visit_lifetime_mut(&mut self, lifetime: &mut Lifetime) {
        if self.0.contains(&lifetime.ident) {
            *lifetime = Lifetime::new("'_", lifetime.span());
        }
    }
}

#[cfg(test)]
#[path = "tests/lifetimes.rs"]
mod tests;
