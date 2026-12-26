use std::cell::Cell;
use std::task::{Context, Poll, Waker};

use duplex_core::ErrorCode;
use duplex_local_messaging::PortError;
use duplex_local_messaging::relay::RelayPort;

use crate::support::Task;

#[test]
fn should_reject_a_second_batch_without_running_its_callback_or_saving_it() {
    let (relay, task) = RelayPort::create_pair();
    let (_, mut receiver) = task.split();
    let commits = Cell::new(0);
    let commit = || commits.update(|n| n + 1);
    let overload = PortError::Rejected(ErrorCode::Overload);

    relay.sender.try_send(vec![1], commit).unwrap();
    assert_eq!(relay.sender.try_send(vec![2], commit), Err(overload));

    let first = Task::complete(receiver.receive_pending()).unwrap();

    assert_eq!(first.bytes(), [1]);
    assert_eq!(relay.sender.try_send(vec![3], commit), Err(overload));
    first.acknowledge();
    assert!(Task::poll(receiver.receive()).is_pending());
    assert_eq!(commits.get(), 1);
}

#[test]
fn should_deliver_one_close_batch_after_acknowledgement() {
    let (relay, task) = RelayPort::create_pair();
    let (_, mut receiver) = task.split();

    relay.sender.try_send(vec![1], || {}).unwrap();
    relay.sender.close(vec![2]);
    relay.sender.close(vec![3]);
    assert_eq!(
        relay.sender.try_send(vec![4], || panic!("closed")),
        Err(PortError::Closed(ErrorCode::ConnectionLoss))
    );

    let first = Task::complete(receiver.receive_pending()).unwrap();

    assert_eq!(first.bytes(), [1]);
    first.acknowledge();
    assert_eq!(Task::complete(receiver.receive()), Some(vec![2]));
    assert_eq!(Task::complete(receiver.receive()), None);
}

#[test]
fn should_discard_the_close_batch_on_drop_without_acknowledgement() {
    let (relay, task) = RelayPort::create_pair();
    let (mut sender, mut receiver) = task.split();

    relay.sender.try_send(vec![1], || {}).unwrap();

    let receipt = Task::complete(receiver.receive_pending()).unwrap();

    relay.sender.close(vec![2]);
    drop(receipt);

    assert_eq!(Task::complete(receiver.receive()), None);
    Task::complete(sender.send(b"reverse")).unwrap();
}

#[test]
fn should_wait_for_driver_completion_before_releasing_the_sender() {
    let (mut relay, task) = RelayPort::create_pair();
    let (mut sender, _) = task.split();
    let receipt = relay.receiver.control();
    let cx = Context::from_waker(Waker::noop());

    Task::complete(sender.send(b"input")).unwrap();
    assert_eq!(
        relay.receiver.poll_receive(&cx),
        Poll::Ready(Some(b"input".to_vec()))
    );
    assert!(Task::poll(sender.flush()).is_pending());
    assert!(relay.receiver.poll_receive(&cx).is_pending());
    receipt.acknowledge();
    Task::complete(sender.flush()).unwrap();
}
