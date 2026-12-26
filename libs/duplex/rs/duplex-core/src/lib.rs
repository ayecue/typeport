mod connection_id;
pub mod definition;
mod flavour;
mod protocol;
mod requirements;

pub use connection_id::ConnectionId;
pub use definition::{CORE, ErrorCode, FrameKind, Requirement, Role, Version, Violation};
pub use flavour::{HealthCheck, HealthCheckSetting, TransportFlavour};
pub use protocol::*;
pub use requirements::{Capabilities, MessageRequirementTable, SecurityLevel};

/// Minimum protocol contract required by generated Duplex modules.
pub const GENERATED_CODE_1_0: () = ();
