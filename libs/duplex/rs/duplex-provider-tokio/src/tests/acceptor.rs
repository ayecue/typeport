use super::*;

#[test]
fn should_accept_again_at_once_after_an_error_about_one_connection() {
    for kind in [
        ErrorKind::ConnectionAborted,
        ErrorKind::ConnectionReset,
        ErrorKind::Interrupted,
    ] {
        assert_eq!(
            Acceptor::compute_retry_delay(&io::Error::from(kind)),
            Duration::ZERO
        );
    }
}

#[test]
fn should_wait_after_running_out_of_resources() {
    let resource_error = io::Error::from_raw_os_error(24);

    assert_eq!(
        Acceptor::compute_retry_delay(&resource_error),
        RESOURCE_RETRY_DELAY
    );
    assert_eq!(
        Acceptor::compute_retry_delay(&io::Error::from(ErrorKind::OutOfMemory)),
        RESOURCE_RETRY_DELAY
    );
}

#[tokio::test(flavor = "current_thread")]
async fn should_accept_every_connection() {
    let acceptor = Acceptor::new(TcpListener::bind("127.0.0.1:0").await.expect("binds"));
    let address = acceptor.local_addr().expect("an address");

    for _ in 0..3 {
        let connection_future = TcpStream::connect(address);
        let ((accepted_stream, peer_address), connect_result) =
            tokio::join!(acceptor.accept(), connection_future);
        let connected_stream = connect_result.expect("connects");

        assert_eq!(
            peer_address,
            connected_stream.local_addr().expect("an address")
        );
        assert_eq!(accepted_stream.peer_addr().expect("a peer"), peer_address);
    }
}

#[test]
fn should_not_wait_on_refused_or_would_block_and_should_wait_on_timeout() {
    assert_eq!(
        Acceptor::compute_retry_delay(&io::Error::from(ErrorKind::ConnectionRefused)),
        Duration::ZERO
    );
    assert_eq!(
        Acceptor::compute_retry_delay(&io::Error::from(ErrorKind::WouldBlock)),
        Duration::ZERO
    );
    assert_eq!(
        Acceptor::compute_retry_delay(&io::Error::from(ErrorKind::TimedOut)),
        RESOURCE_RETRY_DELAY
    );
}
