use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_core::{ErrorCode, HealthCheck, HealthCheckSetting, TransportFlavour};
use duplex_provider::PendingConnection;
use duplex_test_support::fixtures::login_provider::{Login, ServiceRouter, Session};
use duplex_test_support::fixtures::{Directory, login_client};
use duplex_test_support::future::Executor;

use crate::support::handshake::LoginFixture;

#[test]
fn should_refuse_a_member_whose_open_is_dropped() {
    let (member, mut service, queue) = LoginFixture::create_pair();

    service.handle_connect(|_, connection| drop(connection));

    let _listener = service.listen().unwrap();

    queue.deliver();
    assert_eq!(member.close_reason(), Some(ErrorCode::DroppedMessage));
}

#[test]
fn should_wait_for_an_open_settled_later() {
    let (member, mut service, queue) = LoginFixture::create_pair();
    let connection_slot: Rc<RefCell<Option<PendingConnection<Login>>>> = Rc::default();
    let stored_slot = Rc::clone(&connection_slot);

    service.handle_connect(move |_, connection| {
        stored_slot.replace(Some(connection));
    });

    let service = service.listen().unwrap();

    queue.deliver();

    let initial_connection = member.connection();

    if let Some(connection) = connection_slot.take() {
        connection.accept(Session {
            greeting: "later".to_owned(),
        });
    }

    queue.deliver();
    assert_eq!(initial_connection, None);
    assert!(member.connection().is_some());
    assert_eq!(service.connection(), member.connection());
}

#[test]
fn should_accept_by_the_router_of_the_service() {
    let (member, mut service, queue) = LoginFixture::create_pair();

    Directory.attach(&mut service);

    let _listener = service.listen().unwrap();

    queue.deliver();

    let whoami = member
        .send(&login_client::Whoami {})
        .expect("the whoami request is sent");

    queue.deliver();
    assert_eq!(Executor::poll_ready_output(whoami), Ok("ada".to_owned()));
}

#[test]
fn should_generate_the_flavours_of_a_protocol() {
    let flavours = <Login as duplex_core::Protocol>::FLAVOURS;

    assert_eq!(
        flavours,
        [
            TransportFlavour {
                transport_name: "stdio",
                health_check: Some(HealthCheckSetting::On(HealthCheck {
                    interval: Duration::from_secs(1),
                    close_threshold: 7,
                    ..HealthCheck::DEFAULT
                })),
                stream_window: None,
                timeout: None,
                max_message: None,
            },
            TransportFlavour {
                transport_name: "port",
                health_check: Some(HealthCheckSetting::Off),
                stream_window: None,
                timeout: None,
                max_message: None,
            },
        ]
    );
}

#[test]
fn should_refuse_a_declared_handshake_without_a_handler() {
    let (member, service, queue) = LoginFixture::create_pair();
    let _listener = service.listen().unwrap();

    queue.deliver();
    assert_eq!(member.close_reason(), Some(ErrorCode::UnhandledMessage));
}

#[test]
fn should_ignore_incompatible_repeats_during_acceptance() {
    use duplex_channel::ChannelOptions;
    use duplex_core::{Protocol, Role};
    use duplex_test_support::fixtures::login_provider::{Login, Service, Session};
    use duplex_test_support::frames::{Frame, Version};

    use crate::support::lifecycle::LifecycleDriver;

    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let mut channel = duplex_provider::Provider::<Service, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    );
    let pending = Rc::new(RefCell::new(None));

    channel.handle_connect({
        let pending = Rc::clone(&pending);

        move |_, connection| assert!(pending.replace(Some(connection)).is_none())
    });

    let _listener = channel.listen().unwrap();

    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    transport.driver().receive_slice(
        Login::CHANNEL_ID,
        Role::Client,
        0,
        vec![Frame::Open {
            id: 7,
            core: Version { major: 1, minor: 0 },
            protocol: Version {
                major: Login::VERSION.major,
                minor: Login::VERSION.minor,
            },
            fingerprint: Login::VERSIONS[usize::from(Login::VERSION.minor)].fingerprint,
            payload: duplex_test_support::binary::BinaryCodec::encode_bytes(
                &Directory::create_credentials(),
            ),
        }],
    );
    transport.driver().receive_slice(
        Login::CHANNEL_ID,
        Role::Client,
        0,
        vec![Frame::Open {
            id: 7,
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 2, minor: 0 },
            fingerprint: 0,
            payload: vec![],
        }],
    );
    pending.take().unwrap().accept(Session {
        greeting: "accepted".to_owned(),
    });
    LifecycleDriver::drain_tasks(&clock);
    assert!(matches!(
        frames.borrow().as_slice(),
        [(_, Frame::Ack { id: 7, .. })]
    ));
}

#[test]
fn should_ignore_a_completion_from_an_earlier_attempt() {
    use duplex_channel::ChannelOptions;
    use duplex_test_support::fixtures::login_provider::Service;

    let (_member, mut service, queue) = LoginFixture::create_pair();
    let slot = Rc::new(RefCell::new(None));

    service.handle_connect({
        let slot = Rc::clone(&slot);

        move |_, decision| {
            slot.replace(Some(decision));
        }
    });

    let listener = service.listen().unwrap();

    queue.deliver();

    let previous = slot.take().unwrap();
    let transport = queue.transport(duplex_core::Role::Provider);

    drop(listener);
    queue.deliver();

    let mut service =
        duplex_provider::Provider::<Service, _>::new(&transport, ChannelOptions::default());

    service.handle_connect({
        let slot = Rc::clone(&slot);

        move |_, decision| {
            slot.replace(Some(decision));
        }
    });

    let listener = service.listen().unwrap();

    queue.deliver();

    let current = slot.take().unwrap();

    previous.accept(Session {
        greeting: "stale".to_owned(),
    });
    queue.deliver();
    assert!(listener.connection().is_none());
    current.accept(Session {
        greeting: "welcome".to_owned(),
    });
    queue.deliver();
    assert!(listener.connection().is_some());
}

#[test]
fn should_limit_a_provider_policy_to_one_operation_for_each_event() {
    use duplex_channel::ChannelOptions;
    use duplex_channel::endpoint::Registration;
    use duplex_test_support::fixtures::calculator_provider::Calculator;
    use duplex_test_support::frames::Frame;
    use typecast_binary::Binary;

    use crate::support::handshake::{PolicyFixture, ProviderMisuse};
    use crate::support::lifecycle::LifecycleDriver;

    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let channel = Registration::<Calculator, _, Binary>::new(&transport, ChannelOptions::default())
        .attach(ProviderMisuse, PolicyFixture::VALIDATION)
        .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    transport.driver().open_calculator(53);
    LifecycleDriver::drain_tasks(&clock);
    assert!(channel.close_reason().is_none());
    assert!(channel.connection().is_none());
    assert!(matches!(
        frames.borrow().as_slice(),
        [(_, Frame::Listen), (_, Frame::Refuse { id: 53, reason, .. })] if *reason == u32::from(ErrorCode::UnhandledMessage)
    ));
}

#[test]
fn should_limit_a_client_policy_to_one_operation_for_each_event() {
    use duplex_channel::ChannelOptions;
    use duplex_channel::endpoint::Registration;
    use duplex_core::{ConnectionId, Protocol, Role};
    use duplex_test_support::fixtures::calculator_client::{Calculation, User};
    use duplex_test_support::frames::{Frame, Version};
    use typecast_binary::Binary;

    use crate::support::handshake::{ClientMisuse, PolicyFixture};
    use crate::support::lifecycle::LifecycleDriver;

    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let channel = Registration::<User, _, Binary>::new(&transport, ChannelOptions::default())
        .attach(ClientMisuse, PolicyFixture::VALIDATION)
        .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    assert!(channel.close_reason().is_none());
    assert!(channel.connection().is_none());
    for (id, connection) in [
        (ClientMisuse::OPEN_ID + 1, 6),
        (ClientMisuse::OPEN_ID, 7),
        (ClientMisuse::OPEN_ID, 8),
    ] {
        transport.driver().receive_slice(
            Calculation::CHANNEL_ID,
            Role::Provider,
            0,
            vec![Frame::Ack {
                id,
                connection,
                core: Version { major: 1, minor: 0 },
                protocol: Version { major: 1, minor: 1 },
                fingerprint: 0,
                deprecation: None,
                payload: Vec::new(),
            }],
        );
    }

    LifecycleDriver::drain_tasks(&clock);
    assert!(channel.close_reason().is_none());
    assert_eq!(channel.connection(), ConnectionId::new(7));
    assert!(matches!(
        frames.borrow().as_slice(),
        [(
            _,
            Frame::Open {
                id: ClientMisuse::OPEN_ID,
                ..
            }
        )]
    ));
}

#[test]
fn should_process_only_the_first_of_several_opens_deferred_by_a_close() {
    use duplex_channel::ChannelOptions;
    use duplex_core::{ConnectionId, Protocol, Role};
    use duplex_test_support::fixtures::calculator_provider::{Calculation, Calculator};
    use duplex_test_support::frames::{Frame, Key, Slice, Version};

    use crate::support::CalculatorFixture;
    use crate::support::lifecycle::LifecycleDriver;

    for first_is_compatible in [true, false] {
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
        let channel = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);
        driver.open_calculator(7);
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(channel.connection(), Some(ConnectionId::FIRST));
        frames.borrow_mut().clear();

        let opens = [
            (8, first_is_compatible),
            (9, !first_is_compatible),
            (10, true),
        ]
        .map(|(id, is_compatible)| Frame::Open {
            id,
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 1, minor: 1 },
            fingerprint: Calculation::VERSIONS[1].fingerprint ^ u32::from(!is_compatible),
            payload: Vec::new(),
        });
        let session = CalculatorFixture::create_batch(
            Role::Client,
            1,
            vec![
                CalculatorFixture::create_add_request(1, 1, 2),
                Frame::Close {
                    reason: ErrorCode::ClosedChannel.into(),
                },
            ],
        );
        let handshake = CalculatorFixture::create_batch(Role::Client, 0, opens.into());

        // The queued request makes the Close wait for dispatch, which starts after the batch.
        driver.transport().receive(Slice::encode_slices(
            session.core,
            &[(Key::Route, session), (Key::Route, handshake)],
        ));

        LifecycleDriver::drain_tasks(&clock);

        if first_is_compatible {
            assert!(matches!(
                frames.take().as_slice(),
                [(_, Frame::Ack { id: 8, .. })]
            ));
            assert!(channel.connection().is_some());
        } else {
            assert!(matches!(
                frames.take().as_slice(),
                [(_, Frame::Refuse { id: 8, reason, .. }), (_, Frame::Listen)]
                    if *reason == u32::from(ErrorCode::VersionMismatch)
            ));
            assert_eq!(channel.connection(), None);
            driver.open_calculator(11);
            LifecycleDriver::drain_tasks(&clock);
            assert!(matches!(
                frames.take().as_slice(),
                [(_, Frame::Ack { id: 11, .. })]
            ));
        }
    }
}

#[test]
fn should_distinguish_a_stale_commit_from_one_that_waits_for_capacity() {
    use duplex_channel::ChannelOptions;
    use duplex_channel::endpoint::{Commit, Registration};
    use duplex_test_support::fixtures::calculator_provider::Calculator;
    use typecast_binary::Binary;

    use crate::support::handshake::{CommitRecorder, PolicyFixture};
    use crate::support::lifecycle::{LifecycleDriver, MAX_BUFFERED_BYTES};

    for (is_full, closes, expected) in [
        (false, false, Commit::Installed),
        (true, false, Commit::WaitForCapacity),
        (false, true, Commit::Stale),
        (true, true, Commit::Stale),
    ] {
        let outcomes = Rc::default();
        let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
        let channel = Registration::<Calculator, _, Binary>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .attach(
            CommitRecorder(Rc::clone(&outcomes)),
            PolicyFixture::VALIDATION,
        )
        .unwrap();
        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);
        if is_full {
            driver.set_pressure(MAX_BUFFERED_BYTES);
        }

        if closes {
            let channel = channel.clone();

            driver.on_capacity(move || channel.close(ErrorCode::ClosedChannel));
        }

        driver.open_calculator(7);
        assert_eq!(*outcomes.borrow(), [expected]);
        assert_eq!(
            channel.connection().is_some(),
            expected == Commit::Installed
        );
    }
}
