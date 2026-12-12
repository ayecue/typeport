mod definition;
mod protocol;
mod size;
mod version;

pub use definition::{CoreUse, Definition};
pub use protocol::{
    Flavour, Handshake, HealthCheckSetting, Message, Peer, Protocol, Response, ResponseBody, Role,
    Security, SecurityLevel, Stream, StreamField,
};
pub use version::Status;

macro_rules! span_getter {
    ($($declaration:ty),* $(,)?) => {
        $(
            impl $declaration {
                #[must_use]
                pub fn span(&self) -> typedef_schema::Span {
                    self.span
                }
            }
        )*
    };
}

span_getter!(Message, Peer, Protocol, StreamField);
