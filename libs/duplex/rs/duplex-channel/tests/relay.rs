use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use duplex_channel::ChannelOptions;
use duplex_core::{ClientSide, ErrorCode, ProviderSide, Role};
use duplex_relay::RelayError;
use duplex_test_support::Memory;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, Confirm};
use duplex_test_support::frames::{Frame, Version};
use duplex_test_support::future::Executor;
use duplex_transport::{Transport, TransportOptions};

use crate::support::lifecycle::{CallbackWaker, LifecycleDriver};
use crate::support::preparation::StartupDriver;
use crate::support::relay::{
    CAPACITY_RETRY, MAX_UNSENT_BYTES, RelayedProvider, SingleRoleDriver, WakeRecorder,
};
use crate::support::security::SecurityFixture;
use crate::support::teardown::TeardownFixture;
use crate::support::{CHANNEL, CONNECTION, CalculatorFixture};

#[test]
fn should_reject_provider_relays_on_client_drivers() {
    SingleRoleDriver::<ClientSide>::check_registration();
}

#[test]
fn should_reject_client_relays_on_provider_drivers() {
    SingleRoleDriver::<ProviderSide>::check_registration();
}

#[test]
fn should_check_protocol_requirements_before_registering_a_relay() {
    use duplex_test_support::fixtures::vault_client::Asker;

    let transport = Transport::prepare(
        SingleRoleDriver::<ClientSide>::default(),
        TransportOptions::default(),
    )
    .start()
    .unwrap();
    let result = duplex_relay::Relay::try_spawn::<User>(&transport, |_| panic!("unexpected port"));

    assert!(matches!(result, Err(RelayError::MissingCapabilities)));

    let result = duplex_relay::Relay::try_spawn::<Asker>(&transport, |_| panic!("unexpected port"));

    assert!(matches!(result, Err(RelayError::Insecure)));
    assert!(!transport.has_channel(CHANNEL, Role::Client));
}

#[test]
fn should_forward_a_batch_polled_before_start() {
    let owner = Transport::prepare(StartupDriver::default(), TransportOptions::default());
    let batch = CalculatorFixture::create_batch(Role::Provider, CONNECTION, vec![Frame::Ping]);
    let (mut relay, mut sender, _receiver) =
        RelayedProvider::spawn_with_batch(owner.transport(), &batch);
    let cancelled = CalculatorFixture::create_batch(Role::Provider, CONNECTION, vec![Frame::Pong]);

    assert!(Executor::poll(&mut Box::pin(sender.send(&cancelled.encode()))).is_pending());

    let wakes = Arc::new(WakeRecorder::default());
    let waker = Waker::from(Arc::clone(&wakes));
    let mut flush = Box::pin(sender.flush());

    assert!(
        flush
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    owner.transport().driver().run_tasks();
    assert!(owner.transport().driver().frames.borrow().is_empty());
    assert!(!wakes.was_woken());

    let transport = owner.start().unwrap();

    transport.driver().run_tasks();
    assert_eq!(*transport.driver().frames.borrow(), [Frame::Ping]);
    assert!(wakes.was_woken());
    assert_eq!(Executor::poll(&mut flush), Poll::Ready(Ok(())));
    assert!(Executor::poll(&mut relay).is_pending());
    transport.driver().run_tasks();
    assert_eq!(*transport.driver().frames.borrow(), [Frame::Ping]);
}

#[test]
fn should_cancel_forwarding_on_reentrant_relay_drop_during_activation() {
    for queued_bytes in [MAX_UNSENT_BYTES - 1, 0] {
        let driver = SingleRoleDriver::<ProviderSide>::default();

        driver.queued_bytes.set(queued_bytes);

        let owner = Transport::prepare(driver, TransportOptions::default());
        let batch = CalculatorFixture::create_batch(Role::Provider, CONNECTION, vec![Frame::Ping]);
        let (relay, mut sender, _receiver) =
            RelayedProvider::spawn_with_batch(owner.transport(), &batch);

        owner
            .transport()
            .driver()
            .on_capacity
            .set(Some(Box::new(move || drop(relay))));

        let transport = owner.start().unwrap();

        assert!(!transport.has_channel(CHANNEL, Role::Provider));
        assert!(matches!(
            Executor::poll(&mut Box::pin(sender.flush())),
            Poll::Ready(Err(_))
        ));
        transport.driver().queued_bytes.set(0);

        // A skipped batch is acknowledged immediately unless a stale reservation blocks it.
        let mut skipped = batch;

        skipped.core += 1;

        let (_replacement, mut sender, _receiver) =
            RelayedProvider::spawn_with_batch(&transport, &skipped);

        assert_eq!(
            Executor::poll(&mut Box::pin(sender.flush())),
            Poll::Ready(Ok(()))
        );
    }
}

#[test]
fn should_flush_an_admitted_batch_before_a_prepared_relay_closes() {
    let owner = Transport::prepare(StartupDriver::default(), TransportOptions::default());
    let batch = CalculatorFixture::create_batch(Role::Provider, CONNECTION, vec![Frame::Ping]);
    let (mut relay, mut sender, _receiver) =
        RelayedProvider::spawn_with_batch(owner.transport(), &batch);

    owner.transport().close_all(ErrorCode::Denial);

    let transport = owner.start().unwrap();

    transport.driver().run_tasks();
    assert!(matches!(
        Executor::poll(&mut Box::pin(sender.send(&batch.encode()))),
        Poll::Ready(Err(_))
    ));
    assert!(Executor::poll(&mut relay).is_ready());
    transport.driver().run_tasks();
    assert_eq!(
        *transport.driver().frames.borrow(),
        [
            Frame::Ping,
            RelayedProvider::create_close(ErrorCode::Denial),
        ]
    );
}

#[test]
fn should_forward_a_batch_polled_during_security_negotiation() {
    for stalled in [false, true] {
        let (client, provider, queue) = SecurityFixture::create_authenticated_transports();
        let mut port = None;
        let _client_relay =
            duplex_relay::Relay::spawn_channel(&client, CHANNEL, Role::Client, |p| port = Some(p));
        let (_sender, mut receiver) = port.unwrap().split();
        let batch = CalculatorFixture::create_batch(Role::Provider, CONNECTION, vec![Frame::Ping]);
        let (_relay, mut sender, _receiver) = RelayedProvider::spawn_with_batch(&provider, &batch);

        assert!(Executor::poll(&mut Box::pin(sender.flush())).is_pending());
        assert_eq!(provider.driver().sequence(), 0);
        if stalled {
            queue.stall(Role::Provider, MAX_UNSENT_BYTES);
        }

        queue.deliver();
        if stalled {
            assert!(Executor::poll(&mut Box::pin(sender.flush())).is_pending());
            assert!(Executor::poll(&mut Box::pin(receiver.receive())).is_pending());
            queue.resume(Role::Provider);
            queue.advance(CAPACITY_RETRY);
            queue.deliver();
        }

        assert_eq!(
            Executor::poll(&mut Box::pin(sender.flush())),
            Poll::Ready(Ok(()))
        );
        assert_eq!(
            Executor::poll(&mut Box::pin(receiver.receive())),
            Poll::Ready(Some(batch.encode()))
        );
    }
}

#[test]
fn should_preserve_sender_roles_in_relay_traffic_and_close_frames() {
    for (local, remote) in [
        (Role::Client, Role::Provider),
        (Role::Provider, Role::Client),
    ] {
        let (client, provider, queue) = Memory::create_transports();
        let transport = match local {
            Role::Client => &client,
            Role::Provider => &provider,
        };
        let mut port = None;
        let mut relay =
            duplex_relay::Relay::try_spawn_channel(transport, CHANNEL, local, |p| port = Some(p))
                .unwrap();
        let (mut sender, mut receiver) = port.unwrap().split();
        let ping = CalculatorFixture::create_batch(remote, CONNECTION, vec![Frame::Ping]).encode();

        queue.post(local, ping.clone());
        queue.deliver();
        assert!(queue.is_paused(local));
        assert_eq!(
            Executor::poll(&mut Box::pin(receiver.receive())),
            Poll::Ready(Some(ping))
        );
        assert!(Executor::poll(&mut relay).is_pending());
        assert!(!queue.is_paused(local));

        let pong = CalculatorFixture::create_batch(local, CONNECTION, vec![Frame::Pong]);

        assert_eq!(
            Executor::poll(&mut Box::pin(sender.send(&pong.encode()))),
            Poll::Ready(Ok(()))
        );
        assert!(Executor::poll(&mut relay).is_pending());
        assert_eq!(queue.queued_slices(), [pong]);
        queue.take_batches();

        transport.close_all(ErrorCode::Denial);

        let close = RelayedProvider::create_close(ErrorCode::Denial);
        let outgoing = CalculatorFixture::create_batch(local, CONNECTION, vec![close.clone()]);
        let incoming = CalculatorFixture::create_batch(remote, CONNECTION, vec![close]).encode();

        assert_eq!(queue.queued_slices(), [outgoing]);
        assert_eq!(
            Executor::poll(&mut Box::pin(receiver.receive())),
            Poll::Ready(Some(incoming))
        );
    }
}

#[test]
fn should_close_the_remote_connection_on_malformed_port_input() {
    let mut relay = RelayedProvider::create();

    relay.inject_request(1);
    relay.expect_request(1);

    let mut sender = relay.take_sender();
    let mut batch = CalculatorFixture::create_batch(
        Role::Provider,
        CONNECTION,
        vec![RelayedProvider::create_response(1)],
    )
    .encode();

    batch[1] = 2;
    assert_eq!(
        Executor::poll(&mut Box::pin(sender.send(&batch))),
        std::task::Poll::Ready(Ok(()))
    );

    let _ = relay.poll_completion();

    relay.queue.run_tasks();
    assert!(relay.poll_completion().is_ready());
    assert_eq!(
        relay.take_frames().last(),
        Some(&RelayedProvider::create_close(ErrorCode::MalformedMessage))
    );
    assert!(matches!(
        Executor::poll(&mut Box::pin(sender.flush())),
        std::task::Poll::Ready(Err(_))
    ));
}

#[test]
fn should_reserve_capacity_for_large_batches() {
    for detach in [false, true] {
        let (_client, transport, queue) = Memory::create_transports();
        let mut port = None;
        let mut large =
            duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |p| {
                port = Some(p);
            });
        let (mut sender, _receiver) = port.unwrap().split();
        let mut port = None;
        let mut small =
            duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Client, |p| {
                port = Some(p);
            });
        let (mut sibling, _receiver) = port.unwrap().split();
        let data = duplex_test_support::frames::Frame::ResponseEnd {
            id: 0,
            body: vec![6; 2000],
        };
        let bytes =
            CalculatorFixture::create_batch(Role::Provider, CONNECTION, vec![data]).encode();
        let other = CalculatorFixture::create_batch(
            Role::Client,
            CONNECTION,
            vec![RelayedProvider::create_response(0)],
        )
        .encode();

        queue.stall(Role::Provider, MAX_UNSENT_BYTES - other.len());
        assert!(Executor::poll(&mut Box::pin(sender.send(&bytes))).is_ready());
        assert!(Executor::poll(&mut large).is_pending());
        assert!(Executor::poll(&mut Box::pin(sibling.send(&other))).is_ready());
        assert!(Executor::poll(&mut small).is_pending());
        queue.run_tasks();
        assert_eq!(queue.queued_slices(), []);
        if detach {
            drop(large);
        } else {
            queue.stall(Role::Provider, MAX_UNSENT_BYTES - bytes.len());
            transport.downgrade().resume_writes();
        }

        queue.run_tasks();

        let slices = queue.queued_slices();

        assert_eq!(slices.len(), 1);
        assert_eq!(
            slices[0].sender,
            if detach { Role::Client } else { Role::Provider } as u8
        );
    }
}

#[test]
fn should_rotate_relay_admission() {
    RelayedProvider::check_rotation(false);
    RelayedProvider::check_rotation(true);
}

#[test]
fn should_acknowledge_every_relay_and_wake_drains_after_a_sender_waker_panics() {
    let (_client, transport, queue) = Memory::create_transports();
    let mut peers = [Role::Provider, Role::Client].map(|role| {
        let mut port = None;
        let relay =
            duplex_relay::Relay::spawn_channel(&transport, CHANNEL, role, |p| port = Some(p));
        let (sender, receiver) = port.unwrap().split();

        (role, relay, sender, receiver)
    });

    queue.defer_completion(Role::Provider);
    for (role, relay, sender, _) in &mut peers {
        let mut batch = CalculatorFixture::create_batch(
            *role,
            CONNECTION,
            vec![RelayedProvider::create_response(0)],
        );

        // The relay consumes a batch of another core version without output of its own.
        if *role == Role::Client {
            batch.core += 1;
        }

        assert!(Executor::poll(&mut Box::pin(sender.send(&batch.encode()))).is_ready());
        assert!(Executor::poll(relay).is_pending());
        queue.run_tasks();
    }

    let recorders = [(); 2].map(|()| Arc::new(WakeRecorder::default()));
    let wakers = [
        CallbackWaker::create(|| panic!("sender waker")),
        Waker::from(Arc::clone(&recorders[0])),
    ];
    let mut writes = peers
        .iter_mut()
        .zip(&wakers)
        .map(|((_, _, sender, _), waker)| {
            let mut flush = Box::pin(sender.flush());

            assert!(
                flush
                    .as_mut()
                    .poll(&mut Context::from_waker(waker))
                    .is_pending()
            );

            flush
        })
        .collect::<Vec<_>>();
    let mut drain = Box::pin(transport.drain());

    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&Waker::from(Arc::clone(
                &recorders[1]
            ))))
            .is_pending()
    );

    let payload = TeardownFixture::catch(|| transport.driver().complete_write());

    TeardownFixture::assert_message(&*payload, "sender waker");
    assert!(recorders.iter().all(|recorder| recorder.was_woken()));
    for write in &mut writes {
        assert_eq!(Executor::poll(write), std::task::Poll::Ready(Ok(())));
    }

    assert!(Executor::poll(&mut drain).is_ready());
}

#[test]
fn should_reset_the_capacity_turn_and_resume_the_next_relay_after_a_waker_panics() {
    let mut first = RelayedProvider::create();
    let transport = first.transport.clone();
    let queue = first.queue.clone();
    let mut port = None;
    let mut second = duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Client, |p| {
        port = Some(p);
    });
    let (mut sender, _receiver) = port.unwrap().split();
    let response = RelayedProvider::create_response(0);
    // The relay acknowledges a batch of another core version without output of its own.
    let mut skipped =
        CalculatorFixture::create_batch(Role::Provider, CONNECTION, vec![response.clone()]);
    let batch = CalculatorFixture::create_batch(Role::Client, CONNECTION, vec![response.clone()]);

    skipped.core += 1;
    queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    first.send_batch(&skipped);
    assert!(first.poll_completion().is_pending());
    assert!(Executor::poll(&mut Box::pin(sender.send(&batch.encode()))).is_ready());
    assert!(Executor::poll(&mut second).is_pending());

    let wakes = Arc::new(WakeRecorder::default());

    assert!(
        first
            .poll_with_waker(&Waker::from(Arc::clone(&wakes)))
            .is_pending()
    );
    assert!(
        first
            .poll_flush_with_waker(&CallbackWaker::create(|| panic!("sender waker")))
            .is_pending()
    );
    queue.stall(Role::Provider, 0);

    let payload = TeardownFixture::catch(|| transport.downgrade().resume_writes());

    TeardownFixture::assert_message(&*payload, "sender waker");
    assert!(wakes.was_woken());
    queue.run_tasks();
    assert_eq!(first.take_frames(), [response]);
    for id in 1..4 {
        first.send(RelayedProvider::create_response(id));
        assert!(first.poll_completion().is_pending());
        queue.run_tasks();
        assert_eq!(first.take_frames(), [RelayedProvider::create_response(id)]);
    }
}

#[test]
fn should_accept_channel_messages_after_the_last_relay_panics_on_its_capacity_turn() {
    let (client, transport, queue) = Memory::create_transports();
    let options = ChannelOptions::without_health_checks();
    let _user = duplex_client::Client::<User, _>::new(&client, options.clone())
        .connect()
        .unwrap();
    let calculator = duplex_provider::Provider::<Calculator, _>::new(&transport, options)
        .listen()
        .unwrap();

    queue.deliver();

    let mut port = None;
    let mut relay = duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Client, |p| {
        port = Some(p);
    });
    let (mut sender, _receiver) = port.unwrap().split();
    // The relay acknowledges a batch of another core version without output of its own.
    let mut batch = CalculatorFixture::create_batch(
        Role::Client,
        CONNECTION,
        vec![RelayedProvider::create_response(0)],
    );

    batch.core += 1;
    queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    assert!(Executor::poll(&mut Box::pin(sender.send(&batch.encode()))).is_ready());
    assert!(Executor::poll(&mut relay).is_pending());

    let waker = CallbackWaker::create(|| panic!("sender waker"));

    assert!(
        std::pin::pin!(sender.flush())
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    queue.stall(Role::Provider, 0);

    let payload = TeardownFixture::catch(|| transport.downgrade().resume_writes());

    TeardownFixture::assert_message(&*payload, "sender waker");
    for _ in 0..3 {
        calculator
            .send(&Confirm {
                question: "?".into(),
            })
            .map(drop)
            .unwrap();
        queue.deliver();
    }
}

#[test]
fn should_wake_both_sides_of_a_port_after_the_first_waker_panics() {
    for closes_sender in [false, true] {
        let mut provider = RelayedProvider::create();
        let wakes = Arc::new(WakeRecorder::default());
        let panicking = CallbackWaker::create(|| panic!("first waker"));
        let recording = Waker::from(Arc::clone(&wakes));

        provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
        provider.send(RelayedProvider::create_response(0));

        assert!(provider.poll_with_waker(&panicking).is_pending());
        if closes_sender {
            assert!(provider.poll_receive_with_waker(&recording).is_pending());
        } else {
            assert!(provider.poll_flush_with_waker(&recording).is_pending());
        }

        let weak = provider.transport.downgrade();
        let payload = TeardownFixture::catch(|| weak.handle_disconnect());

        TeardownFixture::assert_message(&*payload, "first waker");
        assert!(wakes.was_woken());
    }
}

#[test]
fn should_pause_reads_after_a_receiver_waker_panics() {
    let mut provider = RelayedProvider::create();

    assert!(
        provider
            .poll_receive_with_waker(&CallbackWaker::create(|| panic!("receiver waker")))
            .is_pending()
    );

    let payload = TeardownFixture::catch(|| provider.inject_request(1));

    TeardownFixture::assert_message(&*payload, "receiver waker");
    assert!(provider.queue.is_paused(Role::Provider));
    provider.expect_request(1);
    assert!(provider.poll_completion().is_pending());
    assert!(!provider.queue.is_paused(Role::Provider));
}

#[test]
fn should_send_the_close_and_resume_reads_after_relay_wakers_panic() {
    let mut provider = RelayedProvider::create();

    provider.inject_request(1);
    assert!(provider.queue.is_paused(Role::Provider));
    assert!(
        provider
            .poll_with_waker(&CallbackWaker::create(|| panic!("relay waker")))
            .is_pending()
    );

    let transport = provider.transport.clone();
    let payload = TeardownFixture::catch(|| transport.close_all(ErrorCode::Denial));

    TeardownFixture::assert_message(&*payload, "relay waker");
    provider.queue.run_tasks();
    assert_eq!(
        provider.take_frames(),
        [RelayedProvider::create_close(ErrorCode::Denial)]
    );
    assert!(!provider.queue.is_paused(Role::Provider));
    provider.expect_request(1);
    provider.expect_disconnect(ErrorCode::Denial);
}

#[test]
fn should_release_the_reservation_of_a_dropped_relay_after_its_sender_waker_panics() {
    let (_client, transport, queue) = Memory::create_transports();
    let mut port = None;
    let mut large =
        duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |p| port = Some(p));
    let (mut sender, _receiver) = port.unwrap().split();
    let mut port = None;
    let mut small =
        duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Client, |p| port = Some(p));
    let (mut sibling, _receiver) = port.unwrap().split();
    let response = RelayedProvider::create_response(0);
    let bytes = CalculatorFixture::create_batch(
        Role::Provider,
        CONNECTION,
        vec![Frame::ResponseEnd {
            id: 0,
            body: vec![6; 2000],
        }],
    )
    .encode();
    let other = CalculatorFixture::create_batch(Role::Client, CONNECTION, vec![response]).encode();

    queue.stall(Role::Provider, MAX_UNSENT_BYTES - other.len());
    assert!(Executor::poll(&mut Box::pin(sender.send(&bytes))).is_ready());
    assert!(Executor::poll(&mut large).is_pending());
    assert!(Executor::poll(&mut Box::pin(sibling.send(&other))).is_ready());
    assert!(Executor::poll(&mut small).is_pending());

    let waker = CallbackWaker::create(|| panic!("sender waker"));

    assert!(
        std::pin::pin!(sender.flush())
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    let payload = TeardownFixture::catch(|| drop(large));

    TeardownFixture::assert_message(&*payload, "sender waker");
    queue.run_tasks();
    assert_eq!(queue.queued_slices().len(), 1);
    assert_eq!(queue.queued_slices()[0].sender, Role::Client as u8);
}

#[test]
fn should_release_the_reservation_of_a_dropped_relay_when_a_waker_flushes_its_closed_sender() {
    let (_client, transport, queue) = Memory::create_transports();
    let mut port = None;
    let mut large =
        duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |p| port = Some(p));
    let (sender, mut receiver) = port.unwrap().split();
    let mut port = None;
    let mut small =
        duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Client, |p| port = Some(p));
    let (mut sibling, _receiver) = port.unwrap().split();
    let bytes = CalculatorFixture::create_batch(
        Role::Provider,
        CONNECTION,
        vec![Frame::ResponseEnd {
            id: 0,
            body: vec![6; 2000],
        }],
    )
    .encode();
    let other = CalculatorFixture::create_batch(
        Role::Client,
        CONNECTION,
        vec![RelayedProvider::create_response(0)],
    )
    .encode();
    let sender = Arc::new(Mutex::new(sender));
    let was_closed = Arc::new(WakeRecorder::default());

    queue.stall(Role::Provider, MAX_UNSENT_BYTES - other.len());
    assert!(Executor::poll(&mut Box::pin(sender.lock().unwrap().send(&bytes))).is_ready());
    assert!(Executor::poll(&mut large).is_pending());
    assert!(Executor::poll(&mut Box::pin(sibling.send(&other))).is_ready());
    assert!(Executor::poll(&mut small).is_pending());

    let waker = CallbackWaker::create({
        let was_closed = Waker::from(Arc::clone(&was_closed));

        move || {
            let late = CallbackWaker::create(|| panic!("late waker"));
            let mut sender = sender.lock().unwrap();
            let result = std::pin::pin!(sender.flush()).poll(&mut Context::from_waker(&late));

            if matches!(result, Poll::Ready(Err(_))) {
                was_closed.wake_by_ref();
            }
        }
    });

    assert!(
        std::pin::pin!(receiver.receive())
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    drop(large);
    assert!(was_closed.was_woken());
    queue.run_tasks();
    assert_eq!(queue.queued_slices().len(), 1);
    assert_eq!(queue.queued_slices()[0].sender, Role::Client as u8);
}

#[test]
fn should_replace_a_dropped_relay_after_the_driver_panics_while_resuming_reads() {
    let (transport, _clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let mut port = None;
    let relay =
        duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |p| port = Some(p));
    let (mut sender, _receiver) = port.unwrap().split();

    transport
        .driver()
        .receive_calculator(CONNECTION, CalculatorFixture::create_add_request(1, 1, 1));
    transport.driver().on_resume(|| panic!("resume"));

    let payload = TeardownFixture::catch(|| drop(relay));

    TeardownFixture::assert_message(&*payload, "resume");
    assert!(matches!(
        Executor::poll(&mut Box::pin(sender.flush())),
        std::task::Poll::Ready(Err(_))
    ));
    assert!(
        duplex_relay::Relay::try_spawn_channel(&transport, CHANNEL, Role::Provider, drop).is_ok()
    );
}

#[test]
fn should_wake_drains_and_the_sender_of_a_dropped_relay_after_the_scheduler_panics() {
    let (transport, _clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let mut port = None;
    let mut relay =
        duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |p| port = Some(p));
    let (mut sender, _receiver) = port.unwrap().split();
    let batch = CalculatorFixture::create_batch(
        Role::Provider,
        CONNECTION,
        vec![RelayedProvider::create_response(0)],
    )
    .encode();

    transport.driver().set_pressure(MAX_UNSENT_BYTES - 1);
    assert!(Executor::poll(&mut Box::pin(sender.send(&batch))).is_ready());
    assert!(Executor::poll(&mut relay).is_pending());

    let recorders = [(); 2].map(|()| Arc::new(WakeRecorder::default()));
    let wakers = recorders.clone().map(Waker::from);
    let mut drain = std::pin::pin!(transport.drain());

    assert!(
        std::pin::pin!(sender.flush())
            .poll(&mut Context::from_waker(&wakers[0]))
            .is_pending()
    );
    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&wakers[1]))
            .is_pending()
    );
    assert!(recorders.iter().all(|recorder| !recorder.was_woken()));
    transport.driver().on_schedule(|| panic!("schedule"));

    let payload = TeardownFixture::catch(|| drop(relay));

    TeardownFixture::assert_message(&*payload, "schedule");
    assert!(recorders.iter().all(|recorder| recorder.was_woken()));
}

#[test]
fn should_detach_a_relay_when_its_spawn_callback_panics() {
    let (_client, transport, _queue) = Memory::create_transports();
    let payload = TeardownFixture::catch(|| {
        drop(duplex_relay::Relay::try_spawn_channel(
            &transport,
            CHANNEL,
            Role::Provider,
            |_| panic!("spawn"),
        ));
    });

    TeardownFixture::assert_message(&*payload, "spawn");
    assert!(
        duplex_relay::Relay::try_spawn_channel(&transport, CHANNEL, Role::Provider, drop).is_ok()
    );
}

#[test]
fn should_reject_relays_after_disconnect() {
    let (_, transport, _) = Memory::create_transports();

    transport
        .downgrade()
        .handle_disconnect_with_reason(ErrorCode::Denial);

    let result =
        duplex_relay::Relay::try_spawn_channel(&transport, CHANNEL, Role::Provider, |_| {
            panic!("unexpected port")
        });

    assert!(matches!(
        result,
        Err(RelayError::Disconnected(ErrorCode::Denial))
    ));
}

#[test]
fn should_wake_blocked_senders_on_disconnect() {
    let mut provider = RelayedProvider::create();

    provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    provider.send(RelayedProvider::create_response(0));

    let mut sender = provider.take_sender();
    let mut write = std::pin::pin!(sender.send(&[1]));
    let writer = Arc::new(WakeRecorder::default());
    let relay = Arc::new(WakeRecorder::default());
    let waker = Waker::from(writer.clone());
    let mut context = Context::from_waker(&waker);

    assert!(write.as_mut().poll(&mut context).is_pending());
    assert!(
        provider
            .poll_with_waker(&Waker::from(relay.clone()))
            .is_pending()
    );
    provider.transport.downgrade().handle_disconnect();
    assert!(relay.was_woken());
    assert!(writer.was_woken());
    assert!(provider.poll_completion().is_ready());
    assert!(matches!(
        write.poll(&mut context),
        std::task::Poll::Ready(Err(_))
    ));
}

#[test]
fn should_resume_bidirectional_forwarding() {
    let mut provider = RelayedProvider::create();

    for id in 0..128 {
        provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
        provider.send(RelayedProvider::create_response(id));
        provider.inject_request(id);
        assert!(provider.poll_completion().is_pending());
        assert!(provider.poll_flush().is_pending());
        assert!(provider.queue.is_paused(Role::Provider));
        provider.expect_request(id);
        assert!(provider.poll_completion().is_pending());
        assert!(!provider.queue.is_paused(Role::Provider));
        provider.queue.resume(Role::Provider);
        provider.queue.advance(CAPACITY_RETRY);
        assert!(provider.poll_completion().is_pending());
        assert_eq!(
            provider.take_frames(),
            [RelayedProvider::create_response(id)]
        );
        assert!(provider.poll_flush().is_ready());
    }
}

#[test]
fn should_limit_the_port_to_one_batch() {
    let mut provider = RelayedProvider::create();

    provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    provider.send(RelayedProvider::create_response(0));
    for id in 1..1000 {
        assert!(!provider.try_send(RelayedProvider::create_response(id)));
    }

    assert!(provider.poll_completion().is_pending());
    assert_eq!(provider.take_frames(), []);
    assert!(provider.poll_flush().is_pending());

    provider.queue.resume(Role::Provider);
    provider.queue.advance(CAPACITY_RETRY);
    assert!(provider.poll_completion().is_pending());
    assert_eq!(
        provider.take_frames(),
        [RelayedProvider::create_response(0)]
    );
    assert!(provider.poll_flush().is_ready());
}

#[test]
fn should_pause_reads_until_acknowledgement() {
    let mut provider = RelayedProvider::create();

    assert!(provider.poll_completion().is_pending());
    provider.inject_request(1);
    assert!(provider.queue.is_paused(Role::Provider));
    assert!(provider.poll_completion().is_pending());
    assert!(provider.queue.is_paused(Role::Provider));

    provider.expect_request(1);
    assert!(provider.poll_completion().is_pending());
    assert!(!provider.queue.is_paused(Role::Provider));
}

#[test]
fn should_close_only_the_overloaded_relay_when_a_driver_ignores_pause() {
    for extra in [
        CalculatorFixture::create_add_request(2, 1, 1),
        RelayedProvider::create_close(ErrorCode::Denial),
        Frame::Ack {
            id: 1,
            connection: 42,
            core: Version { major: 2, minor: 0 },
            protocol: Version { major: 1, minor: 1 },
            fingerprint: 0,
            deprecation: None,
            payload: Vec::new(),
        },
    ] {
        let mut provider = RelayedProvider::create();
        let mut port = None;
        let mut sibling =
            duplex_relay::Relay::spawn_channel(&provider.transport, CHANNEL, Role::Client, |p| {
                port = Some(p);
            });
        let (mut sender, _receiver) = port.unwrap().split();
        let batch = CalculatorFixture::create_batch(Role::Client, CONNECTION, vec![extra]);

        provider.inject_request(1);
        assert!(provider.queue.is_paused(Role::Provider));
        provider.transport.downgrade().receive(batch.encode());
        provider.queue.run_tasks();
        assert!(provider.poll_completion().is_ready());
        assert!(!provider.queue.is_paused(Role::Provider));
        assert_eq!(provider.transport.end_reason(), None);
        assert_eq!(provider.queue.queued_slices()[0].connection, CONNECTION);
        assert_eq!(
            provider.take_frames(),
            [RelayedProvider::create_close(ErrorCode::Overload)]
        );
        provider.expect_request(1);
        provider.expect_disconnect(ErrorCode::Overload);

        let request = CalculatorFixture::create_add_request(3, 1, 1);
        let batch =
            CalculatorFixture::create_batch(Role::Client, CONNECTION, vec![request.clone()]);

        assert!(matches!(
            Executor::poll(&mut Box::pin(sender.send(&batch.encode()))),
            std::task::Poll::Ready(Ok(()))
        ));
        assert!(Executor::poll(&mut sibling).is_pending());
        assert_eq!(provider.take_frames(), [request]);
    }
}

#[test]
fn should_resume_reads_on_relay_drop() {
    let provider = RelayedProvider::create();

    provider.inject_request(1);
    assert!(provider.queue.is_paused(Role::Provider));

    let queue = provider.queue.clone();
    let _transport = provider.drop_relay();

    assert!(!queue.is_paused(Role::Provider));
}

#[test]
fn should_flush_before_port_shutdown() {
    let mut provider = RelayedProvider::create();

    provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    provider.send(RelayedProvider::create_response(0));
    provider.drop_sender();
    assert!(provider.poll_completion().is_pending());
    assert_eq!(provider.take_frames(), []);

    provider.queue.resume(Role::Provider);
    provider.queue.advance(CAPACITY_RETRY);
    if provider.poll_completion().is_pending() {
        provider.queue.run_tasks();
        provider.queue.advance(CAPACITY_RETRY);
        assert!(provider.poll_completion().is_ready());
    }

    assert_eq!(
        provider.take_frames(),
        [
            RelayedProvider::create_response(0),
            RelayedProvider::create_close(ErrorCode::ConnectionLoss),
        ]
    );
}

#[test]
fn should_complete_stalled_relays_on_disconnect() {
    let mut provider = RelayedProvider::create();

    provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    provider.send(RelayedProvider::create_response(0));
    assert!(provider.poll_completion().is_pending());
    provider.transport.downgrade().handle_disconnect();
    assert!(provider.poll_completion().is_ready());
}

#[test]
fn should_retry_a_deferred_close() {
    let mut provider = RelayedProvider::create();

    provider.inject_request(1);
    provider.expect_request(1);
    provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    provider.transport.close_all(ErrorCode::Denial);
    assert_eq!(provider.take_frames(), []);
    assert!(provider.poll_completion().is_pending());
    provider.queue.resume(Role::Provider);
    provider.queue.advance(CAPACITY_RETRY);
    assert!(provider.poll_completion().is_ready());
    provider.queue.run_tasks();
    assert_eq!(
        provider.take_frames(),
        [RelayedProvider::create_close(ErrorCode::Denial)]
    );
}

#[test]
fn should_discard_a_deferred_close_on_disconnect() {
    let mut provider = RelayedProvider::create();

    provider.inject_request(1);
    provider.expect_request(1);
    provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    provider.transport.close_all(ErrorCode::Denial);
    assert!(provider.poll_completion().is_pending());
    provider.transport.downgrade().handle_disconnect();
    assert!(provider.poll_completion().is_ready());
    assert_eq!(provider.take_frames(), []);
}

#[test]
fn should_forward_with_pending_driver_bytes() {
    let mut provider = RelayedProvider::create();

    provider.send(RelayedProvider::create_response(0));
    assert!(provider.poll_completion().is_pending());
    provider.take_frames();
    provider.queue.stall(Role::Provider, 8192);
    provider.send(RelayedProvider::create_response(1));
    assert!(provider.poll_completion().is_pending());
    assert!(provider.poll_flush().is_pending());
    provider.queue.run_tasks();
    assert!(provider.poll_flush().is_ready());
    assert_eq!(
        provider.take_frames(),
        [RelayedProvider::create_response(1)]
    );

    provider.transport.close_all(ErrorCode::Denial);
    provider.drop_sender();

    assert!(provider.poll_completion().is_ready());
    assert_eq!(
        provider.take_frames(),
        [RelayedProvider::create_close(ErrorCode::Denial)]
    );
}

#[test]
fn should_await_the_close_write_before_completing_drain() {
    for reason in [ErrorCode::Denial, ErrorCode::ConnectionLoss] {
        RelayedProvider::check_close_completion(reason);
    }
}

#[test]
fn should_acknowledge_only_completed_records() {
    let mut provider = RelayedProvider::create();

    provider.queue.defer_completion(Role::Provider);
    provider.send(RelayedProvider::create_response(1));
    assert!(provider.poll_completion().is_pending());
    provider.queue.run_tasks();
    assert_eq!(
        provider.take_frames(),
        [RelayedProvider::create_response(1)]
    );
    for _ in 0..100 {
        assert!(provider.poll_flush().is_pending());
        assert!(!provider.try_send(RelayedProvider::create_response(2)));
    }

    let first = provider.transport.driver().sequence();

    provider.transport.driver().complete_write();
    assert!(provider.poll_flush().is_ready());
    provider.send(RelayedProvider::create_response(2));
    assert!(provider.poll_completion().is_pending());
    provider.queue.run_tasks();
    assert!(provider.poll_flush().is_pending());
    provider.transport.downgrade().complete_write(first);
    assert!(provider.poll_flush().is_pending());
    provider.transport.driver().complete_write();
    assert!(provider.poll_flush().is_ready());
}

#[test]
fn should_preserve_admitted_data_on_local_close() {
    let mut provider = RelayedProvider::create();

    provider.queue.stall(Role::Provider, MAX_UNSENT_BYTES);
    provider.send(RelayedProvider::create_response(1));
    assert!(provider.poll_completion().is_pending());
    provider.transport.close_all(ErrorCode::Denial);
    provider.queue.resume(Role::Provider);
    provider.queue.advance(CAPACITY_RETRY);
    provider.queue.run_tasks();
    assert!(provider.poll_completion().is_ready());
    assert_eq!(
        provider.take_frames(),
        [
            RelayedProvider::create_response(1),
            RelayedProvider::create_close(ErrorCode::Denial),
        ]
    );
}
