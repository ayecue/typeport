use crate::OriginPolicy;

#[test]
fn should_allow_missing_origin_for_every_origin_policy() {
    for policy in [
        OriginPolicy::SameHost,
        OriginPolicy::Exact("https://app.example".to_owned()),
        OriginPolicy::Any,
    ] {
        assert!(policy.allows(None, None));
        assert!(policy.allows(None, Some("other.example")));
    }
}

#[test]
fn should_enforce_same_host_authority_match_and_opaque_or_malformed_origins() {
    let policy = OriginPolicy::SameHost;

    assert!(policy.allows(Some("https://example.com"), Some("example.com")));
    assert!(policy.allows(Some("http://example.com"), Some("example.com")));
    assert!(policy.allows(Some("wss://sub.example.com"), Some("sub.example.com")));

    assert!(!policy.allows(Some("https://example.com:443"), Some("example.com")));
    assert!(!policy.allows(Some("https://example.com"), None));
    assert!(!policy.allows(Some("https://evil.example"), Some("example.com")));
    assert!(!policy.allows(Some("null"), Some("example.com")));
    assert!(!policy.allows(Some("example.com"), Some("example.com")));
    assert!(policy.allows(Some("custom://example.com"), Some("example.com")));
}

#[test]
fn should_match_exact_origin_case_sensitively_and_any_origin_permissively() {
    let exact = OriginPolicy::Exact("https://app.example.com".to_owned());

    assert!(exact.allows(Some("https://app.example.com"), None));
    assert!(!exact.allows(Some("https://app.example.com/"), Some("app.example.com")));
    assert!(!exact.allows(Some("https://APP.example.com"), Some("app.example.com")));
    assert!(!exact.allows(Some("null"), Some("app.example.com")));

    let any = OriginPolicy::Any;

    assert!(any.allows(Some("null"), None));
    assert!(any.allows(Some("https://anywhere.invalid"), Some("unrelated")));
    assert!(any.allows(Some("not a url at all"), None));
}
