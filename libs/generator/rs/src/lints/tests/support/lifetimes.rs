use quote::ToTokens;
use syn::ItemImpl;
use syn::visit_mut::VisitMut;

use super::super::LifetimeElision;

pub fn elide(item: ItemImpl) -> String {
    let mut item = item;

    LifetimeElision.visit_item_impl_mut(&mut item);

    item.to_token_stream().to_string()
}
