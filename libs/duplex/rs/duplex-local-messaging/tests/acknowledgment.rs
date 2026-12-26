use std::pin::pin;

use duplex_core::ErrorCode;
use duplex_local_messaging::{Port, PortError};

use crate::support::Task;

#[test]
fn should_block_the_next_send_until_the_current_batch_is_acknowledged() {
    let (a, b) = Port::create_pair();
    let (mut sender, _) = a.split();
    let (_, mut receiver) = b.split();

    Task::complete(sender.send(b"first")).unwrap();
    assert!(Task::poll(sender.flush()).is_pending());

    let first = Task::complete(receiver.receive_pending()).unwrap();

    assert_eq!(first.bytes(), b"first");

    let mut second = pin!(sender.send(b"second"));

    assert!(Task::poll(&mut second).is_pending());
    first.acknowledge();
    Task::complete(&mut second).unwrap();
    assert_eq!(Task::complete(receiver.receive()).unwrap(), b"second");
}

#[test]
fn should_discard_a_cancelled_send() {
    let (a, b) = Port::create_pair();
    let (mut sender, _) = a.split();
    let (_, mut receiver) = b.split();

    Task::complete(sender.send(b"a")).unwrap();
    assert!(Task::poll(sender.send(b"b")).is_pending());
    assert_eq!(Task::complete(receiver.receive()).unwrap(), b"a");
    Task::complete(sender.flush()).unwrap();
    assert!(Task::poll(receiver.receive()).is_pending());
}

#[test]
fn should_close_only_the_abandoned_direction() {
    let (a, b) = Port::create_pair();
    let (mut sender, mut input) = a.split();
    let (mut return_path, mut receiver) = b.split();

    Task::complete(sender.send(b"first")).unwrap();
    drop(Task::complete(receiver.receive_pending()).unwrap());

    let error = PortError::Closed(ErrorCode::ConnectionLoss);

    assert_eq!(Task::complete(sender.flush()), Err(error));
    assert_eq!(Task::complete(sender.send(b"second")), Err(error));
    Task::complete(return_path.send(b"response")).unwrap();
    assert_eq!(Task::complete(input.receive()).unwrap(), b"response");
}
