use std::cell::RefCell;
use std::rc::Rc;

use duplex_core::{ErrorCode, Role, VersionConflict};
use duplex_test_support::Memory;
use duplex_test_support::fixtures::legacy_client::Caller;
use duplex_test_support::fixtures::legacy_provider::Server;
use duplex_test_support::frames::{Frame, Version};

use crate::support::versions::{open, refuse};

#[test]
fn should_refuse_a_client_of_an_unsupported_version() {
    let (_caller, _server, queue) = Memory::create_connected_pair::<Caller, Server>();

    queue.post(Role::Provider, open(Version { major: 1, minor: 0 }));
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
            queue.post(Role::Client, refuse(id, reason, protocol, majors));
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
