use duplex_transport_http::{RECEIVED_HEADER, TRANSPORT_HEADER};

use super::{ALLOWED_HEADERS, EXPOSED_HEADERS};

#[test]
fn should_allow_every_header_a_client_sends() {
    let allowed_headers: Vec<&str> = ALLOWED_HEADERS.split(", ").collect();

    assert_eq!(
        allowed_headers,
        [TRANSPORT_HEADER, RECEIVED_HEADER, "content-type"]
    );
}

#[test]
fn should_expose_the_transport_a_first_post_opened() {
    assert_eq!(EXPOSED_HEADERS, TRANSPORT_HEADER);
}
