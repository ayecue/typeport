use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::{ChannelOptions, SendOptions};
use duplex_core::{ErrorCode, Protocol};
use duplex_test_support::Memory;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{
    Add, Calculation, Calculator, CalculatorRouter, Count, Log,
};
use duplex_test_support::fixtures::login_client::Member;
use duplex_test_support::fixtures::login_provider::{
    Credentials, Login, Service, ServiceRouter, Session,
};
use duplex_test_support::fixtures::{Adder, Directory, calculator_client, login_client};
use duplex_test_support::frames::{AliasTable, Key};
use duplex_test_support::future::Executor;
use duplex_transport::Bundle;

use crate::support::CalculatorFixture;
use crate::support::hub::HubProbe;
use crate::support::validation::ValidationFixture;

#[test]
fn should_write_what_its_channels_send_in_one_task_as_one_batch() {
    let (near, _far, queue) = Memory::create_transports();
    let _user = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();
    let _member = duplex_client::Client::<Member, _>::new(&near, ChannelOptions::default())
        .open(&Directory::create_credentials())
        .expect("the login channel writes its handshake credentials");
    let posted_batches = queue.take();

    assert_eq!(posted_batches.len(), 1);

    let channels: Vec<u32> = AliasTable::default()
        .read(&posted_batches[0])
        .iter()
        .map(|slice| slice.channel)
        .collect();

    assert_eq!(
        channels,
        [
            <Calculation as Protocol>::CHANNEL_ID,
            <Login as Protocol>::CHANNEL_ID
        ]
    );
}

#[test]
fn should_announce_an_alias_once_then_use_it() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let mut aliases = AliasTable::default();
    let keys: Vec<Key> = ["first", "second"]
        .into_iter()
        .flat_map(|text| {
            user.send(&CalculatorFixture::create_log(text))
                .expect("the notification is sent");

            queue.take()
        })
        .flat_map(|batch| aliases.read_with_keys(&batch))
        .map(|(key, _)| key)
        .collect();

    assert_eq!(keys, [Key::Announcement(1), Key::Alias(1)]);
}

#[test]
fn should_give_the_alias_of_an_ended_connection_again() {
    let (near, far, queue) = Memory::create_transports();
    let calculator =
        duplex_provider::Provider::<Calculator, _>::new(&far, ChannelOptions::default())
            .listen()
            .unwrap();
    let first = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();

    queue.deliver();

    let mut aliases = AliasTable::default();
    let mut keys = || -> Vec<Key> {
        calculator
            .send(&ValidationFixture::create_progress(Vec::new()))
            .expect("the notification is sent");

        queue
            .take()
            .iter()
            .flat_map(|batch| aliases.read_with_keys(batch))
            .map(|(key, _)| key)
            .collect()
    };
    let announced_keys = keys();

    first.close(ErrorCode::ClosedChannel);
    queue.deliver();
    drop(first);

    let _second = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();

    queue.deliver();

    let reused_keys = keys();

    assert_eq!(announced_keys, [Key::Announcement(1)]);
    assert_eq!(reused_keys, [Key::Announcement(1)]);
}

#[test]
fn should_carry_the_channels_of_two_protocols_over_one_transport() {
    let (near, far, queue) = Memory::create_transports();
    let user = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();
    let member = duplex_client::Client::<Member, _>::new(&near, ChannelOptions::default())
        .open(&Directory::create_credentials())
        .expect("the login channel writes its handshake credentials");
    let mut calculator =
        duplex_provider::Provider::<Calculator, _>::new(&far, ChannelOptions::default());

    Adder.attach(&mut calculator);

    let _calculator = calculator.listen().unwrap();

    let mut service = duplex_provider::Provider::<Service, _>::new(&far, ChannelOptions::default());

    Directory.attach(&mut service);

    let _service = service.listen().unwrap();

    queue.deliver();

    let sum = user
        .send(&calculator_client::Add { a: 2, b: 3 })
        .expect("the request is sent");
    let name = member
        .send(&login_client::Whoami {})
        .expect("the request is sent");

    queue.deliver();
    assert_eq!(Executor::poll_ready_output(sum), Ok(5));
    assert_eq!(Executor::poll_ready_output(name), Ok("ada".to_owned()));
}

#[test]
fn should_refuse_a_second_channel_of_the_same_peer_of_a_protocol() {
    let (near, _far, _queue) = Memory::create_transports();
    let _first = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();
    let second = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default());
    let weak = second.weak_channel();

    assert!(matches!(
        second.connect(),
        Err(duplex_client::ConnectError::Attach(
            duplex_channel::AttachError::Duplicate { .. }
        ))
    ));
    assert!(weak.upgrade().is_none());
}

#[test]
fn should_give_each_channel_its_share_of_a_batch() {
    let (near, far, queue) = Memory::create_transports();
    let user = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();
    let member = duplex_client::Client::<Member, _>::new(&near, ChannelOptions::default())
        .open(&Directory::create_credentials())
        .expect("the login channel writes its handshake credentials");
    let _calculator =
        duplex_provider::Provider::<Calculator, _>::new(&far, ChannelOptions::default())
            .listen()
            .unwrap();
    let mut service = duplex_provider::Provider::<Service, _>::new(&far, ChannelOptions::default());

    service.handle_connect(|open: Credentials, connection| {
        connection.accept(Session {
            greeting: open.user,
        });
    });

    let _service = service.listen().unwrap();

    queue.deliver();

    let long = "x".repeat(30_000);
    let _whoami = member
        .send(&login_client::Whoami {})
        .expect("the request is sent");

    for _ in 0..3 {
        user.send(&CalculatorFixture::create_log(&long))
            .expect("the notification is sent");
    }

    let first = queue.take_batches();

    assert_eq!(first.len(), 1, "a full batch goes out at once");

    let mut aliases = AliasTable::default();
    let frames: Vec<(u32, usize)> = aliases
        .read(&first[0])
        .iter()
        .map(|slice| (slice.channel, slice.frames.len()))
        .collect();

    assert_eq!(
        frames,
        [
            (<Login as Protocol>::CHANNEL_ID, 1),
            (<Calculation as Protocol>::CHANNEL_ID, 1)
        ]
    );

    let remaining_batches = queue.take();
    let logs: usize = remaining_batches
        .iter()
        .flat_map(|batch| aliases.read(batch))
        .map(|slice| slice.frames.len())
        .sum();

    assert_eq!(logs, 2, "what waited goes in the next batch");
}

#[test]
fn should_write_a_batch_for_each_bundle() {
    let (near, _far, queue) = Memory::create_transports();
    let _user = duplex_client::Client::<User, _>::new(&near, HubProbe::create_keyed_options(7))
        .connect()
        .unwrap();
    let _member = duplex_client::Client::<Member, _>::new(&near, ChannelOptions::default())
        .open(&Directory::create_credentials())
        .expect("the login channel writes its handshake credentials");
    let mut aliases = AliasTable::default();
    let channels: Vec<Vec<u32>> = queue
        .take()
        .iter()
        .map(|batch| {
            aliases
                .read(batch)
                .iter()
                .map(|slice| slice.channel)
                .collect()
        })
        .collect();

    assert_eq!(
        channels,
        [
            [<Calculation as Protocol>::CHANNEL_ID],
            [<Login as Protocol>::CHANNEL_ID]
        ]
    );
}

#[test]
fn should_send_a_message_in_the_bundle_it_is_sent_with_after_what_its_channel_sent_before() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    user.send(&CalculatorFixture::create_log("first"))
        .expect("the notification is sent");
    user.send_with(
        &CalculatorFixture::create_log("second"),
        SendOptions {
            bundle: Some(Bundle::Key(1)),
        },
    )
    .expect("the notification is sent");
    user.send(&CalculatorFixture::create_log("third"))
        .expect("the notification is sent");

    let mut aliases = AliasTable::default();
    let frames: Vec<usize> = queue
        .take()
        .iter()
        .map(|batch| {
            aliases
                .read(batch)
                .iter()
                .map(|slice| slice.frames.len())
                .sum()
        })
        .collect();

    assert_eq!(
        frames,
        [1, 1, 1],
        "each waits for what the channel sent before it"
    );
}

#[test]
fn should_reject_attachment_after_disconnect() {
    let (near, _far, queue) = Memory::create_transports();

    near.downgrade().handle_disconnect();

    let client = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default());
    let weak = client.weak_channel();

    assert!(matches!(
        client.connect(),
        Err(duplex_client::ConnectError::Attach(
            duplex_channel::AttachError::TransportEnd(ErrorCode::ConnectionLoss)
        ))
    ));
    assert!(weak.upgrade().is_none());
    queue.run_tasks();
    assert_eq!(queue.timers(), Vec::<std::time::Duration>::new());
}

#[test]
fn should_let_hooks_registered_right_after_a_channel_see_its_first_state() {
    let (near, _far, queue) = Memory::create_transports();
    let user = duplex_client::Client::<User, _>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();
    let handshake_started = Rc::new(Cell::new(false));

    {
        let handshake_started = Rc::clone(&handshake_started);

        user.subscribe_handshake(move |_| handshake_started.set(true));
    }

    queue.run_tasks();
    assert!(handshake_started.get());
}

#[test]
fn should_handle_what_comes_in_once_its_batch_was_read_in_the_order_it_came() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let handled_messages = HubProbe::create_message_recorder(&calculator);

    user.send(&CalculatorFixture::create_log("first"))
        .expect("the notification is sent");

    let _sum = user
        .send(&calculator_client::Add { a: 1, b: 2 })
        .expect("the message is sent");

    user.send(&CalculatorFixture::create_log("last"))
        .expect("the notification is sent");
    queue.step();
    assert_eq!(*handled_messages.borrow(), ["first", "1+2", "last"]);
}

#[test]
fn should_handle_at_most_its_budget_in_a_cycle() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let handled_messages = HubProbe::create_message_recorder(&calculator);
    let _sums: Vec<_> = (0..1500)
        .map(|a| {
            user.send(&calculator_client::Add { a, b: 1 })
                .expect("the message is sent")
        })
        .collect();

    queue.step();
    queue.run_task();

    let first_cycle = handled_messages.borrow().len();

    queue.run_tasks();
    assert_eq!(first_cycle, 1024);
    assert_eq!(handled_messages.borrow().len(), 1500);
}

#[test]
fn should_stop_reading_while_too_much_waits_to_be_handled() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let _handled_messages = HubProbe::create_message_recorder(&calculator);
    let _sums: Vec<_> = (0..5000)
        .map(|a| {
            user.send(&calculator_client::Add { a, b: 1 })
                .expect("the message is sent")
        })
        .collect();

    queue.step();

    let pause_state = queue.is_paused(duplex_core::Role::Provider);

    queue.run_tasks();
    assert!(pause_state);
    assert!(!queue.is_paused(duplex_core::Role::Provider));
}

#[test]
fn should_reject_a_message_timing_out_while_it_waits_to_be_handled_without_handling_it() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let _handled_messages = HubProbe::create_message_recorder(&calculator);
    let handler_count = Rc::new(Cell::new(0));

    {
        let handler_count = Rc::clone(&handler_count);

        calculator.handle(move |_: Count, _response, _next| {
            handler_count.set(handler_count.get() + 1);
        });
    }

    let _sums: Vec<_> = (0..1100)
        .map(|a| {
            user.send(&calculator_client::Add { a, b: 1 })
                .expect("the message is sent")
        })
        .collect();
    let mut stream = user
        .send(&calculator_client::Count { to: 3 })
        .expect("the message is sent");

    queue.step();
    queue.advance(Duration::from_secs(2));
    queue.run_tasks();
    queue.deliver();
    assert_eq!(handler_count.get(), 0);
    assert_eq!(
        Executor::poll_ready_output(stream.start()),
        Err(duplex_transport::Error::Rejection(ErrorCode::Timeout))
    );
}

#[test]
fn should_send_a_response_given_before_its_channel_closes_before_the_close() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let calculator_clone = calculator.clone();

    calculator.handle(move |add: Add, response, _next| {
        response.respond(add.a + add.b);
        calculator_clone.close(ErrorCode::ClosedChannel);
    });

    let sum = user
        .send(&calculator_client::Add { a: 1, b: 2 })
        .expect("the message is sent");

    queue.deliver();
    assert_eq!(Executor::poll_ready_output(sum), Ok(3));
    assert_eq!(user.close_reason(), Some(ErrorCode::ClosedChannel));
}

#[test]
fn should_take_turns_between_its_transports_and_stop_reading_only_the_busy_one() {
    let (busy_user, busy_calculator, busy) = Memory::create_pair::<User, Calculator>();
    let (calm_user, calm_calculator, calm) = Memory::create_pair::<User, Calculator>();

    busy.deliver();
    calm.deliver();

    let _busy_messages = HubProbe::create_message_recorder(&busy_calculator);
    let calm_messages = HubProbe::create_message_recorder(&calm_calculator);
    let _sums: Vec<_> = (0..5000)
        .map(|a| {
            busy_user
                .send(&calculator_client::Add { a, b: 1 })
                .expect("the message is sent")
        })
        .collect();
    let _sum = calm_user
        .send(&calculator_client::Add { a: 1, b: 2 })
        .expect("the message is sent");

    busy.step();
    calm.step();

    let pause_states = (
        busy.is_paused(duplex_core::Role::Provider),
        calm.is_paused(duplex_core::Role::Provider),
    );
    let calm_initial_count = calm_messages.borrow().len();

    busy.run_task();
    assert_eq!(pause_states, (true, false));
    assert_eq!(calm_initial_count, 0);
    assert_eq!(*calm_messages.borrow(), ["1+2"]);
    busy.run_tasks();
    assert!(!busy.is_paused(duplex_core::Role::Provider));
}

#[test]
fn should_share_the_time_budget_across_transports_with_different_clock_origins() {
    let (first_user, first_calculator, first) = Memory::create_connected_pair::<User, Calculator>();
    let (second_user, second_calculator, second) =
        Memory::create_connected_pair::<User, Calculator>();
    let handled = Rc::new(Cell::new(0));

    first.advance(Duration::from_millis(100));
    first_calculator.subscribe::<Log>({
        let queue = first.clone();

        move |log, _| {
            let micros = if log.text == "yield" { 1000 } else { 600 };

            queue.advance(Duration::from_micros(micros));
        }
    });
    second_calculator.subscribe::<Log>({
        let queue = second.clone();
        let handled = Rc::clone(&handled);

        move |_, _| {
            handled.set(handled.get() + 1);
            queue.advance(Duration::from_micros(400));
        }
    });

    first_user
        .send(&CalculatorFixture::create_log("yield"))
        .unwrap();
    first_user
        .send(&CalculatorFixture::create_log("next turn"))
        .unwrap();
    first.step();
    for text in ["first", "second"] {
        second_user
            .send(&CalculatorFixture::create_log(text))
            .unwrap();
    }

    second.step();
    assert_eq!(handled.get(), 0);

    // The first transport uses 600 µs, leaving time for one more handler.
    first.run_task();
    assert_eq!(handled.get(), 1);
    second.run_tasks();
    assert_eq!(handled.get(), 2);
}

#[test]
fn should_resume_other_connections_when_the_scheduled_transport_drops() {
    let (busy_user, busy_calculator, busy) = Memory::create_connected_pair::<User, Calculator>();
    let (other_user, other_calculator, other) = Memory::create_connected_pair::<User, Calculator>();
    let messages = HubProbe::create_message_recorder(&other_calculator);

    busy_calculator.subscribe::<Log>({
        let queue = busy.clone();

        move |_, _| queue.advance(Duration::from_millis(1))
    });
    for text in ["first", "second"] {
        busy_user
            .send(&CalculatorFixture::create_log(text))
            .unwrap();
    }

    busy.step();
    other_user
        .send(&CalculatorFixture::create_log("other"))
        .unwrap();
    other.step();
    assert!(messages.borrow().is_empty());

    drop((busy_user, busy_calculator, busy));
    other.run_tasks();
    assert_eq!(*messages.borrow(), ["other"]);
    assert_eq!(duplex_transport::Hub::current().incoming_count(), 0);
}

#[test]
fn should_schedule_every_transport_of_its_thread() {
    let hub = duplex_transport::Hub::current();
    let initial_transport_count = hub.transport_count();
    let (near, far, _queue) = Memory::create_transports();

    assert_eq!(hub.transport_count(), initial_transport_count + 2);
    drop((near, far));
    assert_eq!(hub.transport_count(), initial_transport_count);
}
