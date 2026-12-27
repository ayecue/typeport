#[path = "support/mod.rs"]
mod support;

use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::endpoint::Payload;
use duplex_core::{CORE, ErrorCode, Protocol, Version};
use duplex_test_support::fixtures::login_client::{Denial, Session};
use duplex_transport::frame::Control;
use typecast_binary::Binary;

use self::support::{HandshakeHarness, LoginProtocol};
use crate::VersionConflict;
use crate::state::ClientState;

#[test]
fn should_open_into_active_session_with_ack_payload_and_matching_connection_id() {
    let harness = HandshakeHarness::start();

    assert!(matches!(harness.client.state(), ClientState::Init(_)));
    assert_eq!(harness.client.state().reason(), None);

    let expected_id = harness.connection;
    let ack_count = Rc::new(RefCell::new(0_u32));
    let ack_count_for_hook = Rc::clone(&ack_count);

    harness.client.subscribe_ack(move |active| {
        assert_eq!(active.id(), expected_id);
        *ack_count_for_hook.borrow_mut() += 1;
    });

    harness.send_control(&harness.ack(
        &Session {
            greeting: "welcome ada".to_owned(),
        },
        None,
    ));

    let ClientState::Active(active) = harness.client.state() else {
        panic!("client enters Active state after valid Ack");
    };

    assert_eq!(active.id(), harness.connection);
    assert_eq!(active.version(), LoginProtocol::VERSION);
    assert_eq!(
        active.ack().map(|session| session.greeting.as_str()),
        Some("welcome ada")
    );
    assert_eq!(active.deprecation(), None);
    assert_eq!(harness.client.state().reason(), None);
    assert_eq!(*ack_count.borrow(), 1);

    harness.client.close(ErrorCode::ClosedChannel);
    assert_eq!(
        harness.client.state().reason(),
        Some(ErrorCode::ClosedChannel)
    );
}

#[test]
fn should_expose_deprecation_note_from_accepted_ack() {
    let harness = HandshakeHarness::start();

    harness.send_control(&harness.ack(
        &Session {
            greeting: "ok".to_owned(),
        },
        Some("move to protocol 2".to_owned()),
    ));

    let ClientState::Active(active) = harness.client.state() else {
        panic!("client enters Active state");
    };
    let (version, note) = active.deprecation().expect("deprecation tuple present");

    assert_eq!(note, "move to protocol 2");
    assert_eq!(version.major, LoginProtocol::VERSION.major);
}

#[test]
fn should_ignore_controls_with_different_open_id_and_still_accept_matching_ack() {
    let harness = HandshakeHarness::start();
    let wrong_id = harness.open.id.wrapping_add(1_000);

    let wrong_ack = HandshakeHarness::with_id(
        &harness.ack(
            &Session {
                greeting: "not yours".to_owned(),
            },
            None,
        ),
        wrong_id,
    );

    harness.send_control(&wrong_ack);
    assert!(matches!(harness.client.state(), ClientState::Init(_)));

    let wrong_refuse = HandshakeHarness::with_id(
        &harness.refuse(
            ErrorCode::Denial,
            CORE,
            harness.open.protocol,
            Vec::new(),
            Vec::new(),
        ),
        wrong_id,
    );

    harness.send_control(&wrong_refuse);
    assert!(matches!(harness.client.state(), ClientState::Init(_)));

    harness.send_control(&harness.ack(
        &Session {
            greeting: "mine".to_owned(),
        },
        None,
    ));
    assert!(matches!(harness.client.state(), ClientState::Active(_)));
}

#[test]
fn should_fail_with_malformed_message_when_ack_payload_cannot_decode() {
    let harness = HandshakeHarness::start();
    let failure_count = Rc::new(RefCell::new(0_u32));
    let count_for_hook = Rc::clone(&failure_count);

    harness.client.subscribe_failure(move |failure| {
        assert_eq!(failure.reason(), ErrorCode::MalformedMessage);
        assert!(failure.refusal().is_none());
        assert!(failure.version_refusal().is_none());
        *count_for_hook.borrow_mut() += 1;
    });

    let bad_ack = HandshakeHarness::with_payload(
        &harness.ack(
            &Session {
                greeting: "ok".to_owned(),
            },
            None,
        ),
        vec![0xff, 0xff, 0xff],
    );

    harness.send_control(&bad_ack);

    assert_eq!(
        harness.client.state().reason(),
        Some(ErrorCode::MalformedMessage)
    );
    assert_eq!(*failure_count.borrow(), 1);
}

#[test]
fn should_fail_version_mismatch_when_ack_fingerprint_or_core_is_unsupported() {
    let fingerprint_harness = HandshakeHarness::start();
    let fingerprint_ack = HandshakeHarness::with_fingerprint(
        &fingerprint_harness.ack(
            &Session {
                greeting: "ok".to_owned(),
            },
            None,
        ),
        fingerprint_harness.open.fingerprint ^ 1,
    );

    fingerprint_harness.send_control(&fingerprint_ack);
    assert_eq!(
        fingerprint_harness.client.state().reason(),
        Some(ErrorCode::VersionMismatch)
    );

    let core_harness = HandshakeHarness::start();
    let core_ack = HandshakeHarness::with_core(
        &core_harness.ack(
            &Session {
                greeting: "ok".to_owned(),
            },
            None,
        ),
        Version {
            major: CORE.major + 10,
            minor: 0,
        },
    );

    core_harness.send_control(&core_ack);
    assert_eq!(
        core_harness.client.state().reason(),
        Some(ErrorCode::VersionMismatch)
    );
}

#[test]
fn should_decode_denial_refusal_and_deny_malformed_denial_gracefully() {
    let denial_payload =
        Payload::encode::<Binary, _>(&Denial::WrongToken, LoginProtocol::REFUSAL_LAYOUT)
            .expect("denial encodes");

    let typed = HandshakeHarness::start();
    let seen_refusal: Rc<RefCell<Option<Denial>>> = Rc::default();
    let seen_clone = Rc::clone(&seen_refusal);

    typed.client.subscribe_failure(move |failure| {
        *seen_clone.borrow_mut() = failure.refusal().copied();
    });
    typed.send_control(&typed.refuse(
        ErrorCode::Denial,
        CORE,
        typed.open.protocol,
        Vec::new(),
        denial_payload,
    ));

    assert_eq!(typed.client.state().reason(), Some(ErrorCode::Denial));

    let ClientState::Failure(failure) = typed.client.state() else {
        panic!("denied open enters Failure state");
    };

    assert_eq!(failure.refusal(), Some(&Denial::WrongToken));
    assert!(failure.version_refusal().is_none());
    assert_eq!(*seen_refusal.borrow(), Some(Denial::WrongToken));

    let malformed = HandshakeHarness::start();

    malformed.send_control(&malformed.refuse(
        ErrorCode::Denial,
        CORE,
        malformed.open.protocol,
        Vec::new(),
        vec![0xff, 0xff],
    ));
    assert_eq!(malformed.client.state().reason(), Some(ErrorCode::Denial));

    let ClientState::Failure(failure) = malformed.client.state() else {
        panic!("malformed denial enters Failure state");
    };

    assert!(failure.refusal().is_none());
}

#[test]
fn should_classify_version_refusals_received_over_wire() {
    let older = HandshakeHarness::start();

    older.send_control(&older.refuse(
        ErrorCode::VersionMismatch,
        CORE,
        Version {
            major: older.open.protocol.major.saturating_sub(1),
            minor: 0,
        },
        Vec::new(),
        Vec::new(),
    ));

    let ClientState::Failure(failure) = older.client.state() else {
        panic!("version mismatch refusal enters Failure state");
    };
    let refusal = failure
        .version_refusal()
        .expect("version refusal detail present");

    assert_eq!(refusal.conflict, VersionConflict::OlderProvider);
    assert!(failure.refusal().is_none());

    let newer = HandshakeHarness::start();

    newer.send_control(&newer.refuse(
        ErrorCode::UnsupportedVersion,
        CORE,
        Version {
            major: newer.open.protocol.major + 5,
            minor: 0,
        },
        Vec::new(),
        Vec::new(),
    ));

    let ClientState::Failure(failure) = newer.client.state() else {
        panic!("unsupported version refusal enters Failure state");
    };

    assert_eq!(
        failure.version_refusal().map(|refusal| refusal.conflict),
        Some(VersionConflict::NewerProvider)
    );

    let non_version = HandshakeHarness::start();

    non_version.send_control(&non_version.refuse(
        ErrorCode::Busy,
        CORE,
        non_version.open.protocol,
        Vec::new(),
        Vec::new(),
    ));

    let ClientState::Failure(failure) = non_version.client.state() else {
        panic!("busy refusal enters Failure state");
    };

    assert_eq!(failure.reason(), ErrorCode::Busy);
    assert!(failure.refusal().is_none());
    assert!(failure.version_refusal().is_none());
}

#[test]
fn should_keep_negotiating_after_listen_input_until_ack_arrives() {
    let harness = HandshakeHarness::start();

    harness.send_control(&Control::Listen);

    assert!(matches!(harness.client.state(), ClientState::Init(_)));
    assert_eq!(harness.client.state().reason(), None);

    harness.send_control(&harness.ack(
        &Session {
            greeting: "after listen".to_owned(),
        },
        None,
    ));
    assert!(matches!(harness.client.state(), ClientState::Active(_)));
}
