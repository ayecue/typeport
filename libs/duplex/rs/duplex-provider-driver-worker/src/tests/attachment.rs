use std::any::TypeId;

use duplex_core::{Capabilities, Role, Side};
use duplex_transport::{DriverCapabilities, RoleAttachment};

use crate::{ProviderWorker, WorkerFamily};

#[test]
fn should_attach_provider_side_and_worker_family_with_provider_capability_only() {
    assert_eq!(
        TypeId::of::<<ProviderWorker as RoleAttachment>::TransportKind>(),
        TypeId::of::<WorkerFamily>()
    );
    assert_eq!(
        <<ProviderWorker as RoleAttachment>::Side as Side>::ROLE,
        Role::Provider
    );
    assert_eq!(
        <ProviderWorker as DriverCapabilities>::CAPABILITIES,
        Capabilities::PROVIDER
    );
    assert!(<ProviderWorker as DriverCapabilities>::CAPABILITIES.contains(Capabilities::PROVIDER));
    assert!(
        !<ProviderWorker as DriverCapabilities>::CAPABILITIES.contains(Capabilities::PERSISTENT)
    );
    assert!(!<ProviderWorker as DriverCapabilities>::CAPABILITIES.contains(Capabilities::CLIENT));
}
