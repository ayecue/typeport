use duplex_core::{
    Channel, ChannelOptions, EntropyUnavailable, ErrorCode, Role, Security, SecurityRole,
};
use duplex_test_support::Memory;
use duplex_test_support::binary::{FixtureFile, format_hex};
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::Calculator;

use crate::support::security::{
    CLIENT_IDENTITY, PROVIDER_IDENTITY, SECURE_FIXTURES, create_authenticated_transports,
    create_calculator, create_identified_security, fill_zeros,
};
use crate::support::{create_log, create_log_recorder};

#[test]
fn should_send_nothing_a_channel_writes_in_the_clear() {
    let (user, calculator, queue) = create_calculator(create_authenticated_transports());
    let log_records = create_log_recorder(&calculator);

    queue.deliver();
    user.send(&create_log("a secret"))
        .expect("the secret log notification is sent");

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
fn should_secure_a_transport_as_the_shared_fixtures_say() {
    let (near, far, queue) = Memory::create_secure_transports(
        create_identified_security(SecurityRole::Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY)
            .with_batch_signatures()
            .with_entropy(fill_zeros),
        create_identified_security(SecurityRole::Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY)
            .with_batch_signatures()
            .with_entropy(fill_zeros),
    );
    let _user = Channel::<User, _>::new(&near, ChannelOptions::without_health_checks());
    let _calculator = Channel::<Calculator, _>::new(&far, ChannelOptions::without_health_checks());
    let delivered_batches = queue.deliver_bytes();

    assert!(delivered_batches.len() >= SECURE_FIXTURES.len());
    for (name, batch) in SECURE_FIXTURES.iter().zip(&delivered_batches) {
        FixtureFile::check(name, &format_hex(batch));
    }
}

#[test]
fn should_close_what_attaches_to_a_transport_it_has_no_secret_randomness_for() {
    let (near, _far, queue) = Memory::create_secure_transports(
        Security::new(SecurityRole::Initiator).with_entropy(|_| Err(EntropyUnavailable)),
        Security::new(SecurityRole::Responder),
    );
    let user = Channel::<User, _>::new(&near, ChannelOptions::default());

    queue.run_tasks();
    assert_eq!(user.close_reason(), Some(ErrorCode::Insecure));
    assert!(queue.take().is_empty(), "sends nothing");
}
