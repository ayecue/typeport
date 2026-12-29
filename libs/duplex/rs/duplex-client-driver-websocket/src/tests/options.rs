use crate::{ConnectError, WebSocketEndpoint};

#[test]
fn should_parse_ws_and_wss_endpoints_with_default_and_explicit_ports_and_ipv6_hosts() {
    let plain = WebSocketEndpoint::parse("ws://localhost").expect("plain ws parses");

    assert_eq!(plain.url(), "ws://localhost");
    assert_eq!(plain.host(), "localhost");
    assert_eq!(plain.port(), 80);
    assert!(!plain.is_tls());

    let secure =
        WebSocketEndpoint::parse("WSS://Example.COM:8443/socket?x=1").expect("secure wss parses");

    assert_eq!(secure.url(), "WSS://Example.COM:8443/socket?x=1");
    assert_eq!(secure.host(), "Example.COM");
    assert_eq!(secure.port(), 8443);
    assert!(secure.is_tls());

    let ipv6_port = WebSocketEndpoint::parse("ws://[::1]:9000/ws").expect("ipv6 port parses");

    assert_eq!(ipv6_port.host(), "::1");
    assert_eq!(ipv6_port.port(), 9000);

    let ipv6_default =
        WebSocketEndpoint::parse("wss://[::1]/ws").expect("ipv6 default port parses");

    assert_eq!(ipv6_default.host(), "::1");
    assert_eq!(ipv6_default.port(), 443);
    assert!(ipv6_default.is_tls());

    let max_port = WebSocketEndpoint::parse("ws://host:65535").expect("u16 max port parses");

    assert_eq!(max_port.port(), 65535);
}

#[test]
fn should_reject_invalid_urls_and_distinguish_unsupported_schemes() {
    for url in [
        "",
        "ws://",
        "ws://user@host",
        "ws://host:65536",
        "ws://host:notaport",
        "ws://::1:80",
        "ws://[::1",
        "ws://[]",
        "ws://[::1]:70000/ws",
        "ws://host/a b",
        "wss://host/\n",
        "ws:/missing-slashes",
    ] {
        let error = WebSocketEndpoint::parse(url).expect_err("url is rejected");

        assert!(
            matches!(error, ConnectError::InvalidUrl(ref value) if value == url),
            "expected InvalidUrl for {url:?}, got {error:?}"
        );
    }

    for (url, scheme) in [
        ("http://host/ws", "http"),
        ("wssx://host", "wssx"),
        ("WS-PLUS://host", "WS-PLUS"),
    ] {
        let error = WebSocketEndpoint::parse(url).expect_err("scheme rejected");

        assert!(
            matches!(error, ConnectError::UnsupportedScheme(ref value) if value == scheme),
            "expected UnsupportedScheme({scheme}) for {url:?}"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn should_accumulate_custom_headers_in_insertion_order_including_repeated_names() {
    let options = crate::ClientOptions::new()
        .with_header("X-Trace", "one")
        .with_header("x-trace", "two")
        .with_nodelay(false);

    assert_eq!(
        options.headers,
        vec![
            ("X-Trace".to_owned(), "one".to_owned()),
            ("x-trace".to_owned(), "two".to_owned()),
        ]
    );
    assert!(!options.nodelay);
    assert!(options.tls.is_none());
}
