use duplex_core::{Capabilities, ClientSide, ProviderSide, Role, Side};

/// A role driver supplies one side for its connected adapter.
pub trait RoleAttachment: 'static {
    type TransportKind: 'static;
    type Side: Side;
}

mod private {
    pub trait Descriptor {}
}

/// Only a pair of complementary attachments can enable both roles.
pub trait DriverCapabilities: private::Descriptor + 'static {
    type TransportKind: 'static;
    const CAPABILITIES: Capabilities;
}

impl<R: RoleAttachment> private::Descriptor for R {}

impl<R: RoleAttachment> DriverCapabilities for R {
    type TransportKind = R::TransportKind;

    const CAPABILITIES: Capabilities = match R::Side::ROLE {
        Role::Client => Capabilities::CLIENT,
        Role::Provider => Capabilities::PROVIDER,
    };
}

pub struct ClientProviderPair<C, P>(C, P);

impl<C, P> ClientProviderPair<C, P>
where
    C: RoleAttachment<Side = ClientSide>,
    P: RoleAttachment<TransportKind = C::TransportKind, Side = ProviderSide>,
{
    pub fn new(client: C, provider: P) -> Self {
        Self(client, provider)
    }

    pub fn into_parts(self) -> (C, P) {
        (self.0, self.1)
    }
}

impl<C, P> private::Descriptor for ClientProviderPair<C, P> {}

impl<C, P> DriverCapabilities for ClientProviderPair<C, P>
where
    C: RoleAttachment<Side = ClientSide>,
    P: RoleAttachment<TransportKind = C::TransportKind, Side = ProviderSide>,
{
    type TransportKind = C::TransportKind;

    const CAPABILITIES: Capabilities = C::CAPABILITIES.with(P::CAPABILITIES);
}
