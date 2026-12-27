use crate::{HttpOptions, Mode, OptionsError};

#[test]
fn should_build_mode_urls_preserving_query_and_trimming_base_trailing_slashes() {
    let options = HttpOptions::new("https://example.com/api/?token=abc");

    let (base, long_poll) = options.urls(Mode::LongPoll).expect("long poll urls");

    assert_eq!(base, long_poll);
    assert_eq!(
        long_poll.path_and_query().unwrap().as_str(),
        "/api/?token=abc"
    );

    let (base, event_stream) = options.urls(Mode::EventStream).expect("event stream urls");

    assert_eq!(base.path_and_query().unwrap().as_str(), "/api/?token=abc");
    assert_eq!(
        event_stream.path_and_query().unwrap().as_str(),
        "/api/events?token=abc"
    );
    assert_eq!(event_stream.scheme_str(), Some("https"));
    assert_eq!(event_stream.authority().unwrap().as_str(), "example.com");

    let (_, stream) = options.urls(Mode::ByteStream).expect("byte stream urls");

    assert_eq!(
        stream.path_and_query().unwrap().as_str(),
        "/api/stream?token=abc"
    );

    let root = HttpOptions::new("http://example.com")
        .urls(Mode::ByteStream)
        .unwrap()
        .1;

    assert_eq!(root.path_and_query().unwrap().as_str(), "/stream");
}

#[test]
fn should_accept_ipv6_literals_and_minimal_positive_limits() {
    let mut ipv6_port = HttpOptions::new("http://[::1]:8080/duplex");

    ipv6_port.max_post_bytes = 1;
    ipv6_port.max_record_bytes = 1;

    let (_, stream) = ipv6_port
        .urls(Mode::ByteStream)
        .expect("ipv6 with port accepted");

    assert_eq!(stream.authority().unwrap().as_str(), "[::1]:8080");
    assert_eq!(stream.path(), "/duplex/stream");

    let ipv6_default_port = HttpOptions::new("http://[::1]/duplex")
        .urls(Mode::EventStream)
        .expect("ipv6 colons in authority not mistaken for invalid port");

    assert_eq!(ipv6_default_port.1.path(), "/duplex/events");
}

#[test]
fn should_reject_zero_limits_before_parsing_url() {
    let mut options = HttpOptions::new("not even a url");

    options.max_post_bytes = 0;
    assert_eq!(
        options.urls(Mode::EventStream),
        Err(OptionsError::InvalidLimit)
    );

    options.max_post_bytes = 10;
    options.max_record_bytes = 0;
    assert_eq!(
        options.urls(Mode::ByteStream),
        Err(OptionsError::InvalidLimit)
    );
}

#[test]
fn should_reject_non_http_urls_credentials_fragments_empty_hosts_and_bad_ports() {
    for url in [
        "ftp://example.com/x",
        "ws://example.com/x",
        "https://user@example.com/x",
        "https://user:pass@example.com/x",
        "https://example.com/x#frag",
        "https://example.com/a\\b",
        "http://:8080/x",
        "http:///x",
        "http://example.com:notaport",
        "http://example.com:99999",
        "not a url",
    ] {
        let options = HttpOptions::new(url);

        assert_eq!(
            options.urls(Mode::EventStream),
            Err(OptionsError::InvalidUrl),
            "expected {url:?} to be rejected"
        );
    }
}
