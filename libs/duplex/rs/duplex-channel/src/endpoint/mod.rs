//! Duplex 1.0 endpoint contract for role packages. Only this crate can register routes,
//! commit controls and install sessions. Message dispatch does not consult the policy.
mod codec;
mod error;
mod policy;
mod reference;
mod registration;
mod transition;

pub use codec::{InterceptOutcome, Payload, SessionCodec};
pub use duplex_core::VersionTable;
pub use error::AttachError;
pub use policy::{Continuation, EndpointPolicy};
pub use reference::WeakChannel;
pub use registration::Registration;
pub use transition::{
    AckControl, Commit, Completion, DeferredInput, FailureDetail, Input, OpenControl,
    RefuseControl, SessionDetail, SessionProposal, Transition,
};
pub(crate) use transition::{ClientHost, ProviderHost, Resume, RoleDetail, TransitionHost};

pub use crate::channel::ValidationSettings;
