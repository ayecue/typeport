use std::io;

use tokio_tungstenite::tungstenite::Error;
use tokio_tungstenite::tungstenite::error::ProtocolError;

use super::SendFailure;

#[test]
fn should_classify_closed_socket_errors_as_disconnect_regardless_of_operation() {
    let errors = [
        Error::ConnectionClosed,
        Error::AlreadyClosed,
        Error::Protocol(ProtocolError::SendAfterClosing),
    ];

    for error in &errors {
        assert!(matches!(
            SendFailure::classify(error, SendFailure::Write),
            SendFailure::Disconnect
        ));
        assert!(matches!(
            SendFailure::classify(error, SendFailure::Flush),
            SendFailure::Disconnect
        ));
        assert!(matches!(
            SendFailure::classify(error, SendFailure::Overload),
            SendFailure::Disconnect
        ));
    }
}

#[test]
fn should_keep_requested_operation_failure_for_non_disconnect_errors() {
    let io_error = Error::Io(io::Error::other("disk full"));

    assert!(matches!(
        SendFailure::classify(&io_error, SendFailure::Write),
        SendFailure::Write
    ));
    assert!(matches!(
        SendFailure::classify(&io_error, SendFailure::Flush),
        SendFailure::Flush
    ));
    assert!(matches!(
        SendFailure::classify(&io_error, SendFailure::Overload),
        SendFailure::Overload
    ));
}
