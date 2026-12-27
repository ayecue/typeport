use std::cell::Cell;
use std::future::Future;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use duplex_client_driver_worker::ClientWorker;
use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_provider_driver_worker::ProviderWorker;
use duplex_transport::{Driver, StartError, TransportOptions};
use duplex_transport_worker::{
    BootstrapError, BootstrapPortTable, ClaimError, InvalidBootstrap, PostMessageDriver,
    WorkerBootstrap, WorkerScope,
};
use futures_core::Stream;
use wasm_bindgen::JsValue;

use crate::support::web::{BootstrapFixture, Port, WorkerGlobal};

#[test]
fn should_route_input_replayed_during_startup_to_registered_channels() {
    WorkerGlobal::install();

    let main = Port::create("", &JsValue::UNDEFINED, "");
    let provider_ping = Port::encode_ping(42, Role::Client);
    let client_ping = Port::encode_ping(7, Role::Provider);
    let provider = Port::create(
        "start",
        &js_sys::Uint8Array::from(provider_ping.as_slice()),
        "",
    );
    let client = Port::create(
        "message",
        &js_sys::Uint8Array::from(client_ping.as_slice()),
        "",
    );
    let observed = [main.clone(), provider.clone(), client.clone()];
    let mut accept = pin!(WorkerBootstrap::accept(move |ports| {
        assert!(ports.has_channel(42) && ports.has_channel(7) && !ports.has_channel(1));

        let transports = BootstrapFixture::claim_all(ports)?;
        let provider = Port::spawn_channel_relay(&transports.1, 42, Role::Provider);
        let client = Port::spawn_channel_relay(&transports.2, 7, Role::Client);

        assert!(observed.iter().all(|port| port.steps().is_empty()));

        Ok::<_, ClaimError>((transports, Cell::new(Some((provider, client)))))
    }));

    assert!(BootstrapFixture::poll_ready(accept.as_mut()).is_none());
    WorkerGlobal::dispatch(&BootstrapFixture::CHANNELS, &[&main, &provider, &client]);

    let scope = BootstrapFixture::poll_ready(accept.as_mut())
        .unwrap()
        .unwrap();
    let (transports, relays) = scope.handles();
    let ((mut provider_relay, provider_port), (mut client_relay, client_port)) =
        relays.take().unwrap();
    let mut context = Context::from_waker(Waker::noop());

    assert_eq!(main.steps(), "close message start");
    assert_eq!(provider.steps(), "close message start");
    assert_eq!(client.steps(), "close message start");
    for (relay_port, ping) in [(provider_port, provider_ping), (client_port, client_ping)] {
        let (_sender, mut receiver) = relay_port.split();

        assert_eq!(
            BootstrapFixture::poll_ready(pin!(receiver.receive())),
            Some(Some(ping))
        );

        let _ = Pin::new(&mut provider_relay).poll(&mut context);
        let _ = Pin::new(&mut client_relay).poll(&mut context);
    }

    assert!(provider.steps().contains("start duplex:received"));
    assert!(client.steps().contains("start duplex:received"));
    assert_eq!(transports.0.end_reason(), None);
}

#[test]
fn should_limit_each_port_to_its_claimed_role() {
    assert!(!PostMessageDriver::<ClientWorker>::CAPABILITIES.contains(Capabilities::PROVIDER));
    assert!(!PostMessageDriver::<ProviderWorker>::CAPABILITIES.contains(Capabilities::CLIENT));
}

#[test]
fn should_stop_started_ports_when_a_later_start_fails() {
    let [main, provider, _] = BootstrapFixture::create_ports();
    let client = Port::create("", &JsValue::UNDEFINED, "start");
    let retained = Rc::new(Cell::new(None));
    let transports = Rc::clone(&retained);
    let mut accept = pin!(WorkerBootstrap::accept(move |ports| {
        transports.set(Some(BootstrapFixture::claim_all(ports)?));

        Ok::<_, ClaimError>(())
    }));

    WorkerGlobal::dispatch(&BootstrapFixture::CHANNELS, &[&main, &provider, &client]);

    assert_eq!(
        BootstrapFixture::poll_ready(accept.as_mut()).unwrap().err(),
        Some(BootstrapError::Start(StartError(ErrorCode::ConnectionLoss)))
    );

    let (first, second, third) = retained.take().unwrap();

    assert!(first.end_reason().is_some());
    assert!(second.end_reason().is_some());
    assert!(third.end_reason().is_some());
    for port in [main, provider, client] {
        assert_eq!(port.steps(), "close message start duplex:disconnected");
        assert!(!port.has_listeners());
        assert!(port.is_closed());
    }
}

#[test]
fn should_accept_another_bootstrap_after_the_second_port_fails_to_start() {
    let [main, _, client] = BootstrapFixture::create_ports();
    let provider = Port::create("", &JsValue::UNDEFINED, "start");
    let mut listener = WorkerBootstrap::listen(BootstrapFixture::claim_all);
    let mut context = Context::from_waker(Waker::noop());

    WorkerGlobal::dispatch(&BootstrapFixture::CHANNELS, &[&main, &provider, &client]);
    assert!(matches!(
        Pin::new(&mut listener).poll_next(&mut context),
        Poll::Ready(Some(Err(BootstrapError::Start(StartError(
            ErrorCode::ConnectionLoss
        )))))
    ));
    assert_eq!(main.steps(), "close message start duplex:disconnected");
    assert_eq!(provider.steps(), "close message start duplex:disconnected");
    assert_eq!(client.steps(), "duplex:disconnected");
    for port in [main, provider, client] {
        assert!(port.is_closed());
        assert!(!port.has_listeners());
    }

    let ports = BootstrapFixture::create_ports();

    WorkerGlobal::dispatch(&BootstrapFixture::CHANNELS, &ports);

    let Poll::Ready(Some(Ok(scope))) = Pin::new(&mut listener).poll_next(&mut context) else {
        panic!("the next bootstrap starts independently");
    };

    for port in &ports {
        assert_eq!(port.steps(), "close message start");
    }

    drop(scope);
    for port in ports {
        assert!(port.is_closed());
        assert!(!port.has_listeners());
    }
}

#[test]
fn should_release_every_port_when_setup_fails() {
    let ports = BootstrapFixture::create_ports();
    let mut accept = pin!(WorkerBootstrap::accept(|ports| {
        ports
            .claim_channel(42, ProviderWorker, TransportOptions::default())
            .unwrap();
        assert_eq!(
            ports
                .claim_channel(42, ProviderWorker, TransportOptions::default())
                .err(),
            Some(ClaimError::MissingChannel(42))
        );

        Err::<(), _>("setup")
    }));

    WorkerGlobal::dispatch(&BootstrapFixture::CHANNELS, &ports);

    assert_eq!(
        BootstrapFixture::poll_ready(accept.as_mut()).unwrap().err(),
        Some(BootstrapError::Setup("setup"))
    );
    for port in ports {
        assert_eq!(port.steps(), "duplex:disconnected");
        assert!(port.is_closed());
    }
}

#[test]
fn should_reject_unclaimed_ports_before_any_start() {
    for claims_main in [true, false] {
        let ports = BootstrapFixture::create_ports();
        let mut accept = pin!(WorkerBootstrap::accept(move |ports| {
            if claims_main {
                ports.claim_main(ClientWorker, TransportOptions::default())?;
                ports.claim_channel(42, ProviderWorker, TransportOptions::default())?;
            }

            Ok::<_, ClaimError>(())
        }));

        WorkerGlobal::dispatch(&BootstrapFixture::CHANNELS, &ports);

        let expected = if claims_main {
            BootstrapError::UnclaimedChannel(7)
        } else {
            BootstrapError::UnclaimedMain
        };

        assert_eq!(
            BootstrapFixture::poll_ready(accept.as_mut()).unwrap().err(),
            Some(expected)
        );
        for port in ports {
            assert_eq!(port.steps(), "duplex:disconnected");
            assert!(port.is_closed());
        }
    }
}

#[test]
fn should_claim_each_transferred_port_only_once() {
    let [main, dedicated, _] = BootstrapFixture::create_ports();
    let mut accept = pin!(WorkerBootstrap::accept(BootstrapFixture::claim_all));

    WorkerGlobal::dispatch(&BootstrapFixture::CHANNELS, &[&main, &main, &dedicated]);

    assert_eq!(
        BootstrapFixture::poll_ready(accept.as_mut()).unwrap().err(),
        Some(BootstrapError::Invalid(InvalidBootstrap::DuplicatePort))
    );
    for port in [main, dedicated] {
        assert_eq!(port.steps(), "duplex:disconnected");
        assert!(port.is_closed());
    }
}

#[test]
fn should_reject_ports_that_do_not_match_the_channel_list() {
    for (channels, expected) in [
        (
            &[42][..],
            InvalidBootstrap::PortCount {
                channels: 1,
                ports: 2,
            },
        ),
        (&[42, 42], InvalidBootstrap::DuplicateChannel(42)),
    ] {
        let ports = BootstrapFixture::create_ports();
        let mut accept = pin!(WorkerBootstrap::accept(|_| -> Result<(), ClaimError> {
            unreachable!("invalid ports reached the setup")
        }));

        WorkerGlobal::dispatch(channels, &ports);

        assert_eq!(
            BootstrapFixture::poll_ready(accept.as_mut()).unwrap().err(),
            Some(BootstrapError::Invalid(expected))
        );
        for port in ports {
            assert_eq!(port.steps(), "duplex:disconnected");
            assert!(port.is_closed());
        }
    }
}

#[test]
fn should_accept_one_bootstrap_and_leave_the_next_to_another_listener() {
    let [first, second, third] = BootstrapFixture::create_ports();
    let claim = |ports: &mut BootstrapPortTable| {
        ports.claim_main(ClientWorker, TransportOptions::default())
    };
    let mut accept = pin!(WorkerBootstrap::accept(claim));
    let mut listener = WorkerBootstrap::listen(claim);
    let mut context = Context::from_waker(Waker::noop());

    WorkerGlobal::dispatch_data(&"application".into());
    WorkerGlobal::dispatch_data(&js_sys::Uint32Array::new_with_length(1));
    WorkerGlobal::dispatch(&[], &[&first]);
    assert!(Pin::new(&mut listener).poll_next(&mut context).is_pending());
    WorkerGlobal::dispatch(&[], &[&second]);
    WorkerGlobal::dispatch(&[], &[&third]);

    let accepted = BootstrapFixture::poll_ready(accept.as_mut())
        .unwrap()
        .unwrap();
    let Poll::Ready(Some(Ok(listened))) = Pin::new(&mut listener).poll_next(&mut context) else {
        panic!("the listener yields the second bootstrap");
    };

    for port in [&first, &second, &third] {
        assert_eq!(port.steps(), "close message start");
    }

    // The third scope was never taken from the listener.
    drop(listener);
    assert!(third.is_closed());
    assert_eq!(third.steps(), "close message start duplex:disconnected");
    assert!(!first.is_closed() && !second.is_closed());

    for (scope, port) in [(accepted, first), (listened, second)] {
        let transport = scope.handles().clone();

        drop::<WorkerScope<_>>(scope);
        assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));
        assert_eq!(port.steps(), "close message start duplex:disconnected");
        assert!(port.is_closed());
        assert!(!port.has_listeners());
    }
}

#[test]
fn should_shut_down_an_accepted_scope_when_the_future_is_dropped() {
    let [main, _, _] = BootstrapFixture::create_ports();
    let accept = WorkerBootstrap::accept(|ports| {
        ports.claim_main(ClientWorker, TransportOptions::default())
    });

    WorkerGlobal::dispatch(&[], &[&main]);
    assert_eq!(main.steps(), "close message start");
    drop(accept);
    assert_eq!(main.steps(), "close message start duplex:disconnected");
    assert!(main.is_closed());
}
