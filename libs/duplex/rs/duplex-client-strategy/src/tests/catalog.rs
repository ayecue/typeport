use crate::Catalog;
use crate::test_support::{
    ClientPeer, FirstMessage, FutureMessage, MismatchedLimit, OutOfBoundsMessage, SecondMessage,
};

#[test]
fn should_match_catalog_entries_by_index_and_declared_limit() {
    assert_eq!(Catalog::<ClientPeer>::MAJOR, 2);
    assert!(Catalog::<ClientPeer>::contains::<FirstMessage>());
    assert!(Catalog::<ClientPeer>::contains::<SecondMessage>());
    assert!(!Catalog::<ClientPeer>::contains::<MismatchedLimit>());
    assert!(!Catalog::<ClientPeer>::contains::<OutOfBoundsMessage>());
    assert!(!Catalog::<ClientPeer>::contains::<FutureMessage>());
}

#[test]
fn should_relax_client_body_limits_only_when_validation_is_disabled() {
    assert_eq!(Catalog::<ClientPeer>::body_limit::<FirstMessage>(true), 64);
    assert_eq!(
        Catalog::<ClientPeer>::body_limit::<FirstMessage>(false),
        usize::MAX
    );
    assert_eq!(Catalog::<ClientPeer>::resolve_limit(true, 0), 0);
    assert_eq!(Catalog::<ClientPeer>::resolve_limit(false, 0), usize::MAX);
    assert_eq!(
        Catalog::<ClientPeer>::resolve_limit(true, usize::MAX),
        usize::MAX
    );
}
