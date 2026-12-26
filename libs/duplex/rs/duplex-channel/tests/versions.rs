use std::cell::RefCell;
use std::rc::Rc;

use duplex_client::VersionConflict;
use duplex_core::{ErrorCode, Role};
use duplex_test_support::Memory;
use duplex_test_support::fixtures::legacy_client::Caller;
use duplex_test_support::fixtures::legacy_provider::Server;
use duplex_test_support::frames::{Frame, Version};

use crate::support::inquiry::inquiry_v1_provider_migration::InquiryMigration1;
use crate::support::inquiry::inquiry_v2_provider_migration::InquiryMigration2;
use crate::support::inquiry::{
    First, Second, inquiry_v1_client as first, inquiry_v3_provider as third,
};
use crate::support::versions::VersionFixture;

#[test]
fn should_refuse_a_client_of_an_unsupported_version() {
    let (_caller, _server, queue) = Memory::create_connected_pair::<Caller, Server>();

    queue.post(
        Role::Provider,
        VersionFixture::open(Version { major: 1, minor: 0 }),
    );
    queue.step();

    let refusals: Vec<Frame> = queue
        .queued_slices()
        .into_iter()
        .filter(|batch| batch.sender == Role::Provider as u8)
        .flat_map(|batch| batch.frames)
        .filter(|frame| matches!(frame, Frame::Refuse { .. }))
        .collect();

    assert_eq!(
        refusals,
        [Frame::Refuse {
            id: 9,
            reason: u32::from(ErrorCode::UnsupportedVersion),
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 1, minor: 1 },
            majors: vec![1],
            payload: Vec::new(),
        }]
    );
}

#[test]
fn should_connect_a_client_of_a_supported_version() {
    let (caller, server, _queue) = Memory::create_connected_pair::<Caller, Server>();

    assert!(caller.connection().is_some());
    assert_eq!(server.connection(), caller.connection());
}

#[test]
fn should_report_which_side_to_update_when_the_provider_refuses_the_client_version() {
    let cases = [
        (
            ErrorCode::VersionMismatch,
            Version { major: 0, minor: 4 },
            vec![0],
        ),
        (
            ErrorCode::VersionMismatch,
            Version { major: 2, minor: 0 },
            vec![2],
        ),
        (
            ErrorCode::UnsupportedVersion,
            Version { major: 1, minor: 3 },
            vec![1],
        ),
        (
            ErrorCode::VersionMismatch,
            Version { major: 1, minor: 1 },
            vec![1],
        ),
    ];
    let refusals: Vec<_> = cases
        .into_iter()
        .map(|(reason, protocol, majors)| {
            let (caller, _server, queue) = Memory::create_pair::<Caller, Server>();
            let failure = Rc::new(RefCell::new(None));

            caller.subscribe_failure({
                let failure = failure.clone();

                move |connection_failure| {
                    *failure.borrow_mut() = connection_failure.version_refusal().cloned();
                }
            });

            let id = queue
                .queued_slices()
                .into_iter()
                .flat_map(|slice| slice.frames)
                .find_map(|frame| match frame {
                    Frame::Open { id, .. } => Some(id),
                    _ => None,
                })
                .expect("the client opens");

            queue.take();
            queue.post(
                Role::Client,
                VersionFixture::refuse(id, reason, protocol, majors),
            );
            queue.step();

            failure.take().expect("the client reports the refusal")
        })
        .collect();

    assert_eq!(
        refusals
            .iter()
            .map(|refusal| (refusal.conflict, refusal.to_string()))
            .collect::<Vec<_>>(),
        [
            (
                VersionConflict::OlderProvider,
                "The provider is at version 0.4 which does not satisfy the client requirement of 1.x. Please \
                 update the provider."
                    .to_owned()
            ),
            (
                VersionConflict::NewerProvider,
                "The provider is at version 2.0 which does not satisfy the client requirement of 1.x. Please \
                 update the client."
                    .to_owned()
            ),
            (
                VersionConflict::NewerProvider,
                "The provider is at version 1.3 which does not satisfy the client requirement of 1.1. Please \
                 update the client."
                    .to_owned()
            ),
            (
                VersionConflict::DefinitionDifference,
                "The provider and the client are both at version 1.1 but their definitions differ; rebuild one \
                 of them."
                    .to_owned()
            ),
        ]
    );
}

#[test]
fn should_apply_adjacent_steps_in_both_directions() {
    use duplex_channel::ChannelOptions;
    use duplex_test_support::future::Executor;

    for reverse in [false, true] {
        let (near, far, queue) = Memory::create_transports();
        let client =
            duplex_client::Client::<first::Client, _>::new(&near, ChannelOptions::default());
        let mut provider =
            duplex_provider::Provider::<third::Provider, _>::new(&far, ChannelOptions::default());

        if reverse {
            Second.attach(&mut provider);
            First.attach(&mut provider);
        } else {
            First.attach(&mut provider);
            Second.attach(&mut provider);
        }

        let caller = client.weak_channel();
        let listener = provider.weak_channel();

        assert!(caller.upgrade().is_none());
        assert!(listener.upgrade().is_none());
        client.handle({
            let caller = caller.clone();

            move |message: first::Confirm, response, _| {
                assert!(caller.upgrade().is_some());
                response.respond(message.value == 19);
            }
        });

        let receipt = std::rc::Rc::new(std::cell::RefCell::new(None));

        provider.handle({
            let receipt = std::rc::Rc::clone(&receipt);
            let listener = listener.clone();

            move |message: third::Ask, response, _| {
                let confirm = listener
                    .upgrade()
                    .unwrap()
                    .send(&third::Confirm {
                        value: message.value,
                    })
                    .unwrap();

                receipt.replace(Some(confirm));
                response.respond(message.value + 1);
            }
        });

        let server = provider.listen().unwrap();
        let user = client.connect().unwrap();
        let response = user.send(&first::Ask { value: 19 }).unwrap();

        queue.deliver();
        assert_eq!(Executor::poll_ready_output(response), Ok(20));
        assert_eq!(
            Executor::poll_ready_output(receipt.take().unwrap()),
            Ok(true)
        );
        drop(user);
        assert!(caller.upgrade().is_none());
        queue.deliver();
        assert!(server.connection().is_none());
        drop(server);
        queue.deliver();
        assert!(listener.upgrade().is_none());
        assert!(
            duplex_provider::Provider::<third::Provider, _>::new(&far, ChannelOptions::default())
                .listen()
                .is_ok()
        );
        assert!(
            duplex_client::Client::<first::Client, _>::new(&near, ChannelOptions::default())
                .connect()
                .is_ok()
        );
    }
}

#[test]
fn should_reject_duplicate_and_missing_migration_steps_before_registration() {
    use duplex_channel::ChannelOptions;
    use duplex_provider::ListenError;

    let (_, far, queue) = Memory::create_transports();

    for duplicate in [false, true] {
        let mut provider =
            duplex_provider::Provider::<third::Provider, _>::new(&far, ChannelOptions::default());
        let link = provider.weak_channel();

        First.attach(&mut provider);
        if duplicate {
            Second.attach(&mut provider);
            First.attach(&mut provider);
        }

        assert!(matches!(
            provider.listen(),
            Err(ListenError::InvalidMigration(_))
        ));
        assert!(link.upgrade().is_none());
        queue.run_tasks();
        assert_eq!(queue.take(), Vec::<Vec<u8>>::new());
    }
}
