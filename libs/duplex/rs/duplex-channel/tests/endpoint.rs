use std::cell::{Cell, RefCell};
use std::rc::Rc;

use duplex_core::{ConnectionId, ErrorCode, Role};
use duplex_test_support::frames::{Frame, Key, Slice};
use duplex_transport::endpoint::RegistrationError;
use duplex_transport::frame::Control;
use duplex_transport::{Bundle, Error};

use crate::support::endpoint::TestEndpoint;
use crate::support::strategy::ReentrantStrategy;
use crate::support::{CHANNEL, CalculatorFixture};

#[test]
fn should_recheck_registration_after_the_factory_returns() {
    let transport = TestEndpoint::start();
    let result = transport.attach_endpoint(CHANNEL, Role::Client, |handle| {
        let _ = TestEndpoint::attach(&transport);

        TestEndpoint::create(handle)
    });

    assert!(matches!(result, Err(RegistrationError::Duplicate)));
    assert!(transport.has_channel(CHANNEL, Role::Client));

    let result = transport.attach_endpoint(CHANNEL, Role::Client, |_| -> Rc<TestEndpoint> {
        panic!("a duplicate must not run the factory")
    });

    assert!(matches!(result, Err(RegistrationError::Duplicate)));
}

#[test]
fn should_revoke_every_handle_before_reusing_a_route() {
    let transport = TestEndpoint::start();
    let (access, endpoint) = TestEndpoint::attach(&transport);
    let copy = endpoint.0.upgrade().unwrap();
    let permit = copy.reserve_write().unwrap();

    access.detach();

    let (next, _) = TestEndpoint::attach(&transport);

    assert!(endpoint.0.upgrade().is_none());
    assert_eq!(
        permit.write(
            TestEndpoint::settings(),
            |_| panic!("detached"),
            || panic!("detached")
        ),
        Err::<(), _>(Error::ChannelEnd(ErrorCode::ClosedChannel))
    );
    assert_eq!(
        copy.try_write(
            TestEndpoint::settings(),
            |_| panic!("detached"),
            || Ok(()),
            || panic!("detached")
        ),
        Err(Error::ChannelEnd(ErrorCode::ClosedChannel))
    );
    assert!(copy.reserve_write().is_none());
    copy.detach();
    next.try_write(
        TestEndpoint::settings(),
        |frames| frames.write_control(&Control::Ping),
        || Ok(()),
        || {},
    )
    .unwrap();
    next.flush_all();
    assert_eq!(*transport.driver().frames.borrow(), [Frame::Ping]);
}

#[test]
fn should_discard_the_frame_when_a_callback_replaces_its_registration() {
    let transport = TestEndpoint::start();
    let (access, _) = TestEndpoint::attach(&transport);
    let result = access.try_write(
        TestEndpoint::settings(),
        |frames| frames.write_control(&Control::Ping),
        || {
            access.detach();

            let (next, _) = TestEndpoint::attach(&transport);

            next.try_write(
                TestEndpoint::settings(),
                |frames| frames.write_control(&Control::Pong),
                || Ok(()),
                || {},
            )?;

            Ok(())
        },
        || panic!("the previous registration cannot commit"),
    );

    assert_eq!(result, Err(Error::ChannelEnd(ErrorCode::ClosedChannel)));
    transport.driver().run_tasks();
    assert_eq!(*transport.driver().frames.borrow(), [Frame::Pong]);
}

#[test]
fn should_retire_strategy_bindings_before_reusing_a_route() {
    let transport = TestEndpoint::start();
    let (access, _) = TestEndpoint::attach(&transport);
    let releases = Rc::new(RefCell::new(Vec::new()));
    let id = ConnectionId::FIRST;

    access
        .register_strategy(ReentrantStrategy::new(Rc::clone(&releases)))
        .unwrap();
    access
        .bind_delivery::<ReentrantStrategy>(id, 1, Bundle::Common, ())
        .unwrap();

    let (first, _) = access.delivery_binding(id, 1).unwrap();

    access.detach();
    assert_eq!(*releases.borrow(), [first]);

    let (next, _) = TestEndpoint::attach(&transport);

    assert_eq!(next.delivery_binding(id, 1), Err(Error::Unavailable));
    next.bind_delivery::<ReentrantStrategy>(id, 1, Bundle::Common, ())
        .unwrap();
    access.release(id);
    assert_ne!(first, next.delivery_binding(id, 1).unwrap().0);
    assert_eq!(*releases.borrow(), [first]);
}

#[test]
fn should_discard_a_binding_when_its_strategy_detaches_the_endpoint() {
    let transport = TestEndpoint::start();
    let (access, endpoint) = TestEndpoint::attach(&transport);
    let releases = Rc::new(RefCell::new(Vec::new()));
    let strategy = ReentrantStrategy::new(Rc::clone(&releases)).with_bind(move || {
        endpoint.0.upgrade().unwrap().detach();
    });

    access.register_strategy(strategy).unwrap();
    assert_eq!(
        access.bind_delivery::<ReentrantStrategy>(ConnectionId::FIRST, 1, Bundle::Common, ()),
        Err(Error::Unavailable)
    );
    assert_eq!(releases.borrow().len(), 1);
    assert!(!transport.has_channel(CHANNEL, Role::Client));
}

#[test]
fn should_forward_only_slices_of_the_registered_role_and_channel() {
    let transport = TestEndpoint::start();
    let (access, _) = TestEndpoint::attach(&transport);
    let client = CalculatorFixture::create_batch(Role::Client, 1, vec![Frame::Ping]);
    let provider = CalculatorFixture::create_batch(Role::Provider, 1, vec![Frame::Pong]);
    let other = Slice {
        channel: CHANNEL + 1,
        ..provider.clone()
    };
    let batch = Slice::encode_slices(
        client.core,
        &[
            (Key::Announcement(1), provider.clone()),
            (Key::Alias(1), provider),
            (
                Key::Route,
                Slice {
                    sender: client.sender,
                    ..other
                },
            ),
            (Key::Route, client),
        ],
    );
    let observed = Cell::new(0);

    assert!(
        access
            .try_forward(&batch, Bundle::Common, &RefCell::default(), |_, _| {
                observed.update(|count| count + 1);
            })
            .unwrap()
    );
    access.flush_all();
    assert_eq!(observed.get(), 1);
    assert_eq!(*transport.driver().frames.borrow(), [Frame::Ping]);
}
