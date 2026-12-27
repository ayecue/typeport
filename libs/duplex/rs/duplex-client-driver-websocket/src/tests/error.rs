use crate::ConnectError;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn should_report_http_status_only_for_http_handshake_failures() {
    assert_eq!(
        ConnectError::InvalidUrl("ws://".to_owned()).http_status(),
        None
    );
    assert_eq!(
        ConnectError::InvalidServerName("bad host".to_owned()).http_status(),
        None
    );

    let closed = ConnectError::Handshake(Box::new(
        tokio_tungstenite::tungstenite::Error::ConnectionClosed,
    ));

    assert_eq!(closed.http_status(), None);
    assert!(
        closed
            .to_string()
            .starts_with("WebSocket handshake failed: ")
    );
}
