use proc_macro2::{Ident, TokenStream, TokenTree};
use syn::visit_mut::{self, VisitMut};
use syn::{GenericParam, ItemImpl, Lifetime};

/// Writes `'_` for an impl's lifetime that its header names once and nothing else names, as
/// `clippy::elidable_lifetime_names` requires: `impl<'a> Metadata for Log<'a>` becomes `impl Metadata for Log<'_>`.
pub(crate) struct LifetimeElision;

struct LifetimeCounter<'a> {
    candidates: &'a [Ident],
    counts: Vec<usize>,
}

impl<'a> LifetimeCounter<'a> {
    fn new(candidates: &'a [Ident]) -> Self {
        Self {
            candidates,
            counts: vec![0; candidates.len()],
        }
    }

    fn record_ident(&mut self, ident: &Ident) {
        for (index, candidate) in self.candidates.iter().enumerate() {
            if ident == candidate {
                self.counts[index] += 1;
            }
        }
    }

    fn scan_tokens(&mut self, tokens: TokenStream) {
        let mut after_apostrophe = false;

        for token in tokens {
            match token {
                TokenTree::Punct(punct) => {
                    after_apostrophe = punct.as_char() == '\'';

                    continue;
                }
                TokenTree::Ident(ident) if after_apostrophe => self.record_ident(&ident),
                TokenTree::Group(group) => self.scan_tokens(group.stream()),
                _ => {}
            }

            after_apostrophe = false;
        }
    }
}

impl VisitMut for LifetimeCounter<'_> {
    fn visit_lifetime_mut(&mut self, lifetime: &mut Lifetime) {
        self.record_ident(&lifetime.ident);
    }

    fn visit_macro_mut(&mut self, mac: &mut syn::Macro) {
        self.scan_tokens(mac.tokens.clone());
    }
}

impl LifetimeElision {
    fn elide(item: &mut ItemImpl) {
        let candidates: Vec<Ident> = item
            .generics
            .params
            .iter()
            .filter_map(|param| match param {
                GenericParam::Lifetime(param)
                    if param.bounds.is_empty() && param.attrs.is_empty() =>
                {
                    Some(param.lifetime.ident.clone())
                }
                _ => None,
            })
            .collect();

        if candidates.is_empty() {
            return;
        }

        let mut header_counter = LifetimeCounter::new(&candidates);

        header_counter.visit_type_mut(&mut item.self_ty);
        if let Some((_, path, _)) = &mut item.trait_ {
            header_counter.visit_path_mut(path);
        }

        let header_counts = header_counter.counts;

        let mut total_counter = LifetimeCounter::new(&candidates);

        visit_mut::visit_item_impl_mut(&mut total_counter, item);

        let total_counts = total_counter.counts;

        let elidable: Vec<Ident> = candidates
            .into_iter()
            .enumerate()
            .filter_map(|(index, ident)| {
                (header_counts[index] == 1 && total_counts[index] == 2).then_some(ident)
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
