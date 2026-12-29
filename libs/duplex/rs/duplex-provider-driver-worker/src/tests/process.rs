use std::any::TypeId;

use duplex_core::{Capabilities, Role, Side};
use duplex_transport::{Driver, DriverCapabilities, RoleAttachment};
use duplex_transport_stream::{StreamDriver, StreamFamily};

use crate::process::{self, ProviderProcess};

#[test]
fn should_attach_provider_process_to_stream_family_for_provider_role_only() {
    assert_eq!(
        TypeId::of::<<ProviderProcess as RoleAttachment>::TransportKind>(),
        TypeId::of::<StreamFamily>()
    );
    assert_eq!(
        <<ProviderProcess as RoleAttachment>::Side as Side>::ROLE,
        Role::Provider
    );
    assert_eq!(
        <ProviderProcess as DriverCapabilities>::CAPABILITIES,
        Capabilities::PROVIDER
    );
    assert_eq!(process::TRANSPORT, "stdio");
    assert!(
        StreamDriver::<ProviderProcess>::CAPABILITIES
            .supports(Role::Provider, Capabilities::PERSISTENT)
    );
    assert!(
        !StreamDriver::<ProviderProcess>::CAPABILITIES.supports(Role::Client, Capabilities::NONE)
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
