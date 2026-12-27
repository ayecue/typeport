use crate::Catalog;
use crate::test_support::{
    FirstMessage, FutureMessage, MismatchedLimit, OutOfBoundsMessage, ProviderPeer, SecondMessage,
};

#[test]
fn should_match_catalog_entries_by_index_and_declared_limit() {
    assert_eq!(Catalog::<ProviderPeer>::MAJOR, 2);
    assert!(Catalog::<ProviderPeer>::contains::<FirstMessage>());
    assert!(Catalog::<ProviderPeer>::contains::<SecondMessage>());
    assert!(!Catalog::<ProviderPeer>::contains::<MismatchedLimit>());
    assert!(!Catalog::<ProviderPeer>::contains::<OutOfBoundsMessage>());
    assert!(!Catalog::<ProviderPeer>::contains::<FutureMessage>());
}

#[test]
fn should_not_apply_client_body_limits_to_provider_output() {
    assert_eq!(
        Catalog::<ProviderPeer>::body_limit::<FirstMessage>(true),
        usize::MAX
    );
    assert_eq!(
        Catalog::<ProviderPeer>::body_limit::<FirstMessage>(false),
        usize::MAX
    );
    assert_eq!(Catalog::<ProviderPeer>::resolve_limit(true, 0), usize::MAX);
    assert_eq!(
        Catalog::<ProviderPeer>::resolve_limit(false, 64),
        usize::MAX
    );
}
