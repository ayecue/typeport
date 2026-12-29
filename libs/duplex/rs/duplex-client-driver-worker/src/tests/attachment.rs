use std::any::TypeId;

use duplex_core::{Capabilities, Role, Side};
use duplex_transport::{DriverCapabilities, RoleAttachment};

use crate::{ClientWorker, WorkerFamily};

#[test]
fn should_attach_client_side_and_worker_family_with_client_capability_only() {
    assert_eq!(
        TypeId::of::<<ClientWorker as RoleAttachment>::TransportKind>(),
        TypeId::of::<WorkerFamily>()
    );
    assert_eq!(
        <<ClientWorker as RoleAttachment>::Side as Side>::ROLE,
        Role::Client
    );
    assert_eq!(
        <ClientWorker as DriverCapabilities>::CAPABILITIES,
        Capabilities::CLIENT
    );
    assert!(<ClientWorker as DriverCapabilities>::CAPABILITIES.contains(Capabilities::CLIENT));
    assert!(!<ClientWorker as DriverCapabilities>::CAPABILITIES.contains(Capabilities::PERSISTENT));
    assert!(!<ClientWorker as DriverCapabilities>::CAPABILITIES.contains(Capabilities::PROVIDER));
}
