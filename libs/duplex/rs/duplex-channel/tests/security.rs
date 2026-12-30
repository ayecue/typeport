use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_client::{VersionConflict, VersionSubject};
use duplex_core::{ErrorCode, Role, Version};
use duplex_test_support::Memory;
use duplex_test_support::binary::{FixtureFile, Hex};
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_transport::{Driver, EntropyUnavailable, Security, SecurityRole, Transport};

use crate::support::CalculatorFixture;
use crate::support::security::{
    CLIENT_IDENTITY, HandshakeDriver, PROVIDER_IDENTITY, SECURE_FIXTURES, SecurityFixture,
};

#[test]
fn should_serialize_handshake_writes() {
    let client = Transport::prepare_with_security(
        HandshakeDriver::default(),
        Security::new(SecurityRole::Initiator),
        duplex_transport::TransportOptions::default(),
    )
    .start()
    .unwrap();
    let provider = Transport::prepare_with_security(
        HandshakeDriver::default(),
        Security::new(SecurityRole::Responder),
        duplex_transport::TransportOptions::default(),
    )
    .start()
    .unwrap();
    let first = client.driver().batch();

    provider.downgrade().receive(first.clone());
    client.downgrade().receive(provider.driver().batch());
    assert_eq!(client.driver().batch(), first);
    HandshakeDriver::acknowledge(&client);
    provider.downgrade().receive(client.driver().batch());
    HandshakeDriver::acknowledge(&client);
    HandshakeDriver::acknowledge(&provider);
    assert!(client.driver().is_writable());
    assert!(provider.driver().is_writable());
}

#[test]
fn should_encrypt_notifications() {
    let (user, calculator, queue) =
        SecurityFixture::create_calculator(SecurityFixture::create_authenticated_transports());
    let log_records = CalculatorFixture::create_log_recorder(&calculator);

    queue.deliver();
    user.send(&CalculatorFixture::create_log("a secret"))
        .expect("log notification failed");

    let posted_batches = queue.take();

    assert!(
        posted_batches
            .iter()
            .all(|batch| !batch.windows(8).any(|window| window == b"a secret"))
    );
    for batch in posted_batches {
        queue.post(Role::Provider, batch);
    }

    queue.deliver();
    assert_eq!(*log_records.borrow(), ["a secret"]);
}

#[test]
fn should_match_secure_transport_fixtures() {
    let (initiator, responder, queue) = Memory::create_secure_transports(
        SecurityFixture::create_identified_security(
            SecurityRole::Initiator,
            CLIENT_IDENTITY,
            PROVIDER_IDENTITY,
        )
        .with_batch_signatures()
        .with_entropy(SecurityFixture::fill_zeros),
        SecurityFixture::create_identified_security(
            SecurityRole::Responder,
            PROVIDER_IDENTITY,
            CLIENT_IDENTITY,
        )
        .with_batch_signatures()
        .with_entropy(SecurityFixture::fill_zeros),
    );
    let _user =
        duplex_client::Client::<User, _>::new(&initiator, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let _calculator = duplex_provider::Provider::<Calculator, _>::new(
        &responder,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let delivered_batches = queue.deliver_bytes();

    assert!(delivered_batches.len() >= SECURE_FIXTURES.len());
    for (name, batch) in SECURE_FIXTURES.iter().zip(&delivered_batches) {
        FixtureFile::check(name, &Hex::format(batch));
    }
}

#[test]
fn should_report_an_older_provider_core_when_the_handshake_fails() {
    let (initiator, _responder, queue) = Memory::create_secure_transports(
        SecurityFixture::create_identified_security(
            SecurityRole::Initiator,
            CLIENT_IDENTITY,
            PROVIDER_IDENTITY,
        )
        .with_batch_signatures()
        .with_entropy(SecurityFixture::fill_zeros),
        Security::new(SecurityRole::Responder),
    );
    let user =
        duplex_client::Client::<User, _>::new(&initiator, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let refusal = Rc::new(RefCell::new(None));

    user.subscribe_failure({
        let refusal = refusal.clone();

        move |failure| {
            assert_eq!(failure.reason(), ErrorCode::VersionMismatch);
            *refusal.borrow_mut() = failure.version_refusal().cloned();
        }
    });
    queue.take();
    queue.post(
        Role::Client,
        Hex::parse(&FixtureFile::get("core1SecureSecond")),
    );
    queue.step();

    let refusal = refusal.take().expect("the client reports the older core");

    assert_eq!(refusal.subject, VersionSubject::Core);
    assert_eq!(refusal.conflict, VersionConflict::OlderProvider);
    assert_eq!(refusal.provider, Version { major: 1, minor: 0 });
    assert!(refusal.is_provider_update());
    assert_eq!(initiator.end_reason(), Some(ErrorCode::VersionMismatch));
    assert_eq!(queue.take(), Vec::<Vec<u8>>::new());
}

#[test]
fn should_close_as_insecure_on_a_malformed_handshake() {
    let (initiator, _responder, queue) = SecurityFixture::create_authenticated_transports();

    queue.take();
    queue.post(Role::Client, vec![0; 8]);
    queue.step();

    assert_eq!(initiator.end_reason(), Some(ErrorCode::Insecure));
}

#[test]
fn should_reject_registration_after_entropy_failure() {
    let owner = Transport::prepare_with_security(
        crate::support::scenarios::runner::Recorder::default(),
        Security::new(SecurityRole::Initiator).with_entropy(|_| Err(EntropyUnavailable)),
        duplex_transport::TransportOptions::default(),
    );
    let initiator = owner.transport().clone();

    assert_eq!(
        owner.start().err(),
        Some(duplex_transport::StartError(ErrorCode::Insecure))
    );

    let user =
        duplex_client::Client::<User, _>::new(&initiator, ChannelOptions::default()).connect();

    assert!(matches!(
        user,
        Err(duplex_client::ConnectError::Attach(
            duplex_channel::AttachError::TransportEnd(ErrorCode::Insecure)
        ))
    ));
    assert_eq!(
        initiator.driver().take_sent_batches(),
        Vec::<Vec<u8>>::new()
    );
}
