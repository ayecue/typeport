use duplex_provider_driver_websocket::OriginPolicy;

#[test]
fn should_allow_the_origins_it_says() {
    let same_host = OriginPolicy::SameHost;
    let exact = OriginPolicy::Exact("http://pages.test".to_owned());
    let any = OriginPolicy::Any;

    let results = [
        same_host.allows(None, Some("api.test")),
        same_host.allows(Some("http://api.test"), Some("api.test")),
        same_host.allows(Some("http://pages.test"), Some("api.test")),
        exact.allows(Some("http://pages.test"), Some("api.test")),
        exact.allows(Some("http://evil.test"), Some("api.test")),
        any.allows(Some("http://evil.test"), Some("api.test")),
    ];

    assert_eq!(results, [true, true, false, true, false, true]);
}
