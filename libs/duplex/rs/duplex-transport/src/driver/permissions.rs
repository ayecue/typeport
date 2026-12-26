use duplex_core::{Capabilities, ClientSide, ProviderSide, Role, Side};

/// A role driver supplies one side for its connected adapter.
pub trait RoleAttachment: 'static {
    type Family: 'static;
    type Side: Side;
}

mod private {
    pub trait Descriptor {}
}

/// Only a pair of complementary attachments can enable both roles.
pub trait DriverRoles: private::Descriptor + 'static {
    type Family: 'static;
    const CAPABILITIES: Capabilities;
}

impl<R: RoleAttachment> private::Descriptor for R {}

impl<R: RoleAttachment> DriverRoles for R {
    type Family = R::Family;

    const CAPABILITIES: Capabilities = match R::Side::ROLE {
        Role::Client => Capabilities::CLIENT,
        Role::Provider => Capabilities::PROVIDER,
    };
}

pub struct Mixed<C, P>(C, P);

impl<C, P> Mixed<C, P>
where
    C: RoleAttachment<Side = ClientSide>,
    P: RoleAttachment<Family = C::Family, Side = ProviderSide>,
{
    pub fn new(client: C, provider: P) -> Self {
        Self(client, provider)
    }

    pub fn into_parts(self) -> (C, P) {
        (self.0, self.1)
    }
}

impl<C, P> private::Descriptor for Mixed<C, P> {}

impl<C, P> DriverRoles for Mixed<C, P>
where
    C: RoleAttachment<Side = ClientSide>,
    P: RoleAttachment<Family = C::Family, Side = ProviderSide>,
{
    type Family = C::Family;

    const CAPABILITIES: Capabilities = C::CAPABILITIES.with(P::CAPABILITIES);
}
