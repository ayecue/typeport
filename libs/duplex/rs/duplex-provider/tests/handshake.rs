use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::endpoint::Payload;
use duplex_channel::{AttachError, ChannelOptions};
use duplex_core::{CORE, ErrorCode, Protocol, Role};
use duplex_provider::{ListenError, Provider, ProviderSender};
use duplex_provider_strategy::Sender as _;
use duplex_test_support::Memory;
use duplex_test_support::fixtures::calculator_v2_provider as v2;
use duplex_test_support::fixtures::login_provider::{Denial, Login, Service, Session};
use duplex_test_support::fixtures::tracking_provider::Tracker;
use duplex_transport::frame::Control;
use typecast_binary::Binary;

use crate::support::{CrossProtocolStep, LoginFixture, StepA, StepB};

#[test]
fn should_accept_login_open_and_emit_matching_ack_with_session_payload_and_hooks() {
    let (near, far, queue) = Memory::create_transports();
    let ack_count = Rc::new(RefCell::new(0_u32));
    let ack_seen = Rc::clone(&ack_count);

    let mut provider =
        Provider::<Service, Memory>::new(&near, ChannelOptions::without_health_checks());

    provider.subscribe_ack(move |_| *ack_seen.borrow_mut() += 1);

    let captured_user = Rc::new(RefCell::new(String::new()));
    let user_for_handler = Rc::clone(&captured_user);

    provider.handle_connect(move |credentials, pending| {
        *user_for_handler.borrow_mut() = credentials.user.clone();
        assert_eq!(credentials.token, "secret");
        pending.accept(Session {
            greeting: format!("hello {}", credentials.user),
        });
    });

    let channel = provider.listen().expect("login provider listens");
    let wire = LoginFixture::attach(channel, near, far, queue);

    assert_eq!(wire.channel.connection(), None);
    wire.deliver_open(42, "ada", "secret");

    assert_eq!(*captured_user.borrow(), "ada");
    assert_eq!(*ack_count.borrow(), 1);
    assert!(wire.channel.connection().is_some());
    assert_eq!(wire.channel.close_reason(), None);

    let controls = wire.outgoing_controls();
    let ack = controls
        .iter()
        .find(|control| matches!(control, Control::Ack { .. }));
    let Some(Control::Ack {
        id,
        connection,
        core,
        protocol,
        payload,
        deprecation,
        ..
    }) = ack
    else {
        panic!("provider emitted no Ack control");
    };

    assert_eq!(*id, 42);
    assert_eq!(Some(*connection), wire.channel.connection());
    assert_eq!(core.major, CORE.major);
    assert_eq!(*protocol, Login::VERSION);
    assert_eq!(deprecation, &None);

    let session: Session = Payload::decode::<Binary, _>(payload, Login::ACK_LAYOUT)
        .expect("ack payload decodes to session");

    assert_eq!(session.greeting, "hello ada");

    let sender = wire.channel.sender().expect("active session has sender");

    assert!(sender.session().is_ok());
    assert!(sender.clone().session().is_ok());
}

#[test]
fn should_deny_login_open_with_typed_denial_refuse_control() {
    let (near, far, queue) = Memory::create_transports();
    let mut provider =
        Provider::<Service, Memory>::new(&near, ChannelOptions::without_health_checks());

    provider.handle_connect(|credentials, pending| {
        assert_eq!(credentials.user, "mallory");
        pending.deny(Denial::UnknownUser);
    });

    let channel = provider.listen().expect("login provider listens");
    let wire = LoginFixture::attach(channel, near, far, queue);

    wire.deliver_open(99, "mallory", "wrong");
    assert_eq!(wire.channel.connection(), None);

    let controls = wire.outgoing_controls();
    let refuse = controls
        .iter()
        .find(|control| matches!(control, Control::Refuse { .. }));
    let Some(Control::Refuse {
        id,
        reason,
        protocol,
        payload,
        ..
    }) = refuse
    else {
        panic!("provider emitted no Refuse control");
    };

    assert_eq!(*id, 99);
    assert_eq!(*reason, ErrorCode::Denial);
    assert_eq!(*protocol, Login::VERSION);

    let decoded: Denial = Payload::decode::<Binary, _>(payload, Login::REFUSAL_LAYOUT)
        .expect("denial payload decodes");

    assert_eq!(decoded, Denial::UnknownUser);
}

#[test]
fn should_refuse_with_dropped_message_when_connect_handler_drops_pending_connection() {
    let (near, far, queue) = Memory::create_transports();
    let mut provider =
        Provider::<Service, Memory>::new(&near, ChannelOptions::without_health_checks());

    provider.handle_connect(|_, _pending| {});

    let channel = provider.listen().expect("login provider listens");
    let wire = LoginFixture::attach(channel, near, far, queue);

    wire.deliver_open(7, "ada", "secret");
    assert_eq!(wire.channel.connection(), None);

    let controls = wire.outgoing_controls();

    assert!(controls.iter().any(|control| matches!(
        control,
        Control::Refuse {
            id: 7,
            reason: ErrorCode::DroppedMessage,
            ..
        }
    )));
}

#[test]
fn should_close_accepted_session_and_revoke_provider_sender_on_close() {
    let (near, far, queue) = Memory::create_transports();
    let mut provider =
        Provider::<Service, Memory>::new(&near, ChannelOptions::without_health_checks());

    provider.handle_connect(|_, pending| {
        pending.accept(Session {
            greeting: "hi".to_owned(),
        });
    });

    let channel = provider.listen().expect("login provider listens");
    let wire = LoginFixture::attach(channel, near, far, queue);

    wire.deliver_open(11, "ada", "secret");

    let sender: ProviderSender<Service, Memory> =
        wire.channel.sender().expect("sender before close");

    assert!(sender.session().is_ok());

    wire.channel.close(ErrorCode::ClosedChannel);
    assert_eq!(wire.channel.close_reason(), Some(ErrorCode::ClosedChannel));
    assert!(sender.session().is_err());
}

#[test]
fn should_reject_duplicate_listener_on_the_same_transport_with_typed_attach_error() {
    let (near, _far, _queue) = Memory::create_transports();

    let first = Provider::<Service, Memory>::new(&near, ChannelOptions::without_health_checks())
        .listen()
        .expect("first login listener attaches");

    let mut second =
        Provider::<Service, Memory>::new(&near, ChannelOptions::without_health_checks());

    second.handle_connect(|_, pending| {
        pending.accept(Session {
            greeting: "two".to_owned(),
        });
    });

    let error = second
        .listen()
        .err()
        .expect("duplicate listener on same transport fails");

    assert_eq!(
        error,
        ListenError::Attach(AttachError::Duplicate {
            channel: Login::CHANNEL_ID,
            role: Role::Provider,
        })
    );
    drop(first);
}

#[test]
fn should_listen_on_non_handshake_protocol_without_connect_handler() {
    let (_near, far, _queue) = Memory::create_transports();

    let provider = Provider::<Tracker, Memory>::new(&far, ChannelOptions::without_health_checks());
    let channel = provider.listen().expect("tracker listens without handler");

    assert_eq!(channel.connection(), None);
    assert_eq!(channel.close_reason(), None);
}

#[test]
fn should_handle_close_control_before_open_without_creating_session() {
    let (near, far, queue) = Memory::create_transports();
    let provider = Provider::<Service, Memory>::new(&near, ChannelOptions::without_health_checks());
    let channel = provider.listen().expect("login provider listens");
    let wire = LoginFixture::attach(channel, near, far, queue);

    wire.deliver_close(ErrorCode::ClosedChannel);
    assert_eq!(wire.channel.connection(), None);
    assert!(
        !wire
            .outgoing_controls()
            .iter()
            .any(|control| matches!(control, Control::Ack { .. }))
    );
}

#[test]
fn should_reject_invalid_migration_graphs_on_listen_with_specific_reasons() {
    let (_near_a, far_a, _queue_a) = Memory::create_transports();
    let mut duplicate =
        Provider::<v2::Calculator, Memory>::new(&far_a, ChannelOptions::without_health_checks());

    duplicate.migrate(StepA);
    duplicate.migrate(StepB);
    assert_eq!(
        duplicate.listen().err(),
        Some(ListenError::InvalidMigration("duplicate older major"))
    );

    let (_near_b, far_b, _queue_b) = Memory::create_transports();
    let mut cross =
        Provider::<v2::Calculator, Memory>::new(&far_b, ChannelOptions::without_health_checks());

    cross.migrate(CrossProtocolStep);
    assert_eq!(
        cross.listen().err(),
        Some(ListenError::InvalidMigration("channel mismatch"))
    );
}

#[test]
fn should_accept_valid_single_migration_chain_on_listen() {
    let (_near, far, _queue) = Memory::create_transports();
    let mut provider =
        Provider::<v2::Calculator, Memory>::new(&far, ChannelOptions::without_health_checks());

    provider.migrate(StepB);

    assert!(provider.listen().is_ok());
}

#[test]
fn should_defer_login_acceptance_until_pending_connection_is_settled_later() {
    use duplex_provider::PendingConnection;

    let (near, far, queue) = Memory::create_transports();
    let slot: Rc<RefCell<Option<PendingConnection<Login>>>> = Rc::default();
    let slot_for_handler = Rc::clone(&slot);
    let mut provider =
        Provider::<Service, Memory>::new(&near, ChannelOptions::without_health_checks());

    provider.handle_connect(move |_, pending| {
        slot_for_handler.replace(Some(pending));
    });

    let channel = provider.listen().expect("login provider listens");
    let wire = LoginFixture::attach(channel, near, far, queue);

    wire.deliver_open(55, "ada", "secret");

    assert_eq!(wire.channel.connection(), None);

    slot.borrow_mut()
        .take()
        .expect("pending connection stored")
        .accept(Session {
            greeting: "deferred hello".to_owned(),
        });
    wire.flush();

    assert!(wire.channel.connection().is_some());

    let controls = wire.outgoing_controls();
    let ack = controls.iter().find_map(|control| match control {
        Control::Ack { payload, .. } => Some(payload),
        _ => None,
    });
    let payload = ack.expect("deferred accept emits Ack");
    let session: Session =
        Payload::decode::<Binary, _>(payload, Login::ACK_LAYOUT).expect("ack payload decodes");

    assert_eq!(session.greeting, "deferred hello");
}
