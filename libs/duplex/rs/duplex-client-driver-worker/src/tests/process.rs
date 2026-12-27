use std::any::TypeId;

use duplex_core::{Capabilities, Role, Side};
use duplex_transport::{Driver, DriverCapabilities, RoleAttachment};
use duplex_transport_stream::{StreamDriver, StreamFamily};

use crate::process::{self, ClientProcess};

#[test]
fn should_attach_client_process_to_stream_family_for_client_role_only() {
    assert_eq!(
        TypeId::of::<<ClientProcess as RoleAttachment>::TransportKind>(),
        TypeId::of::<StreamFamily>()
    );
    assert_eq!(
        <<ClientProcess as RoleAttachment>::Side as Side>::ROLE,
        Role::Client
    );
    assert_eq!(
        <ClientProcess as DriverCapabilities>::CAPABILITIES,
        Capabilities::CLIENT
    );
    assert_eq!(process::TRANSPORT, "stdio");
    assert!(
        StreamDriver::<ClientProcess>::CAPABILITIES
            .supports(Role::Client, Capabilities::PERSISTENT)
    );
    assert!(
        !StreamDriver::<ClientProcess>::CAPABILITIES.supports(Role::Provider, Capabilities::NONE)
    );
}

#[cfg(feature = "child")]
#[test]
fn should_default_panic_policy_to_exit_101_and_distinguish_continue() {
    use process::PanicPolicy;

    assert_eq!(PanicPolicy::EXIT_CODE, 101);
    assert_eq!(PanicPolicy::default(), PanicPolicy::Exit(101));
    assert_ne!(PanicPolicy::Continue, PanicPolicy::Exit(0));
    assert_ne!(PanicPolicy::Exit(1), PanicPolicy::Exit(2));

    let PanicPolicy::Exit(code) = PanicPolicy::Exit(23) else {
        panic!("expected exit variant");
    };

    assert_eq!(code, 23);
}
