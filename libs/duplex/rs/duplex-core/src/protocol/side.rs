use crate::Role;

mod private {
    pub trait Marker {}
}

/// A local peer's role, independent of its connection policy.
pub trait Side: private::Marker + Sized + 'static {
    type Opposite: Side<Opposite = Self>;
    const ROLE: Role;
}

pub struct ClientSide;
pub struct ProviderSide;
impl private::Marker for ClientSide {}
impl private::Marker for ProviderSide {}
impl Side for ClientSide {
    type Opposite = ProviderSide;

    const ROLE: Role = Role::Client;
}

impl Side for ProviderSide {
    type Opposite = ClientSide;

    const ROLE: Role = Role::Provider;
}
