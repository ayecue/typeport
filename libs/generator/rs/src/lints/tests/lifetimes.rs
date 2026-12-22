use quote::ToTokens;
use support::elide;
use syn::ItemImpl;

#[path = "support/lifetimes.rs"]
mod support;

#[test]
fn should_elide_a_lifetime_that_only_the_header_names_once() {
    let elided = elide(syn::parse_quote! {
        impl<'a> Metadata for Log<'a> {
            const TAGS: &'static [Tag] = &[];
        }
    });

    assert_eq!(
        elided,
        quote::quote! {
            impl Metadata for Log<'_> {
                const TAGS: &'static [Tag] = &[];
            }
        }
        .to_string()
    );
}

#[test]
fn should_keep_a_lifetime_that_is_named_again() {
    for item in [
        syn::parse_quote! {
            impl<'a> BorrowDecode<'a, Binary> for LogRef<'a> {}
        },
        syn::parse_quote! {
            impl<'a> LogRef<'a> {
                fn text(&self) -> &'a str { self.text }
            }
        },
        syn::parse_quote! {
            impl<'a, T: 'a> Holder<'a> for T {}
        },
        syn::parse_quote! {
            impl<'a> Log<'a> {
                fn create() -> Self { make!('a) }
            }
        },
    ] {
        let source = (&item as &ItemImpl).to_token_stream().to_string();

        assert_eq!(elide(item), source);
    }
}
