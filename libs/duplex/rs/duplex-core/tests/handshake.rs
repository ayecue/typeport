use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_core::{
    ErrorCode, HealthCheck, HealthCheckSetting, PendingConnection, TransportFlavour,
};
use duplex_test_support::fixtures::login_provider::{Login, ServiceRouter, Session};
use duplex_test_support::fixtures::{Directory, login_client};
use duplex_test_support::future::poll_ready_output;

use crate::support::handshake::create_login_pair;

#[test]
fn should_refuse_a_member_whose_open_is_dropped() {
    let (member, service, queue) = create_login_pair();

    service.handle_connect(|_, connection| drop(connection));
    queue.deliver();
    assert_eq!(member.close_reason(), Some(ErrorCode::DroppedMessage));
}

#[test]
fn should_wait_for_an_open_settled_later() {
    let (member, service, queue) = create_login_pair();
    let connection_slot: Rc<RefCell<Option<PendingConnection<Login>>>> = Rc::default();
    let stored_slot = Rc::clone(&connection_slot);

    service.handle_connect(move |_, connection| {
        stored_slot.replace(Some(connection));
    });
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
    let (member, service, queue) = create_login_pair();

    Directory.attach(&service);
    queue.deliver();

    let whoami = member
        .send(&login_client::Whoami {})
        .expect("the whoami request is sent");

    queue.deliver();
    assert_eq!(poll_ready_output(whoami), Ok("ada".to_owned()));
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
