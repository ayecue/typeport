use super::WebSocketOptions;

#[test]
fn should_allow_the_origins_it_says() {
    let own_options = WebSocketOptions::default();
    let other_options = WebSocketOptions {
        allow_origin: Some("http://pages.test".to_owned()),
        ..WebSocketOptions::default()
    };
    let allow_results = [
        own_options.allows_origin(None, Some("api.test")),
        own_options.allows_origin(Some("http://api.test"), Some("api.test")),
        own_options.allows_origin(Some("http://pages.test"), Some("api.test")),
        other_options.allows_origin(Some("http://pages.test"), Some("api.test")),
        other_options.allows_origin(Some("http://evil.test"), Some("api.test")),
    ];

    assert_eq!(allow_results, [true, true, false, true, false]);
}
