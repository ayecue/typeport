use typecast_core::StringLayout;

use crate::{Capabilities, SecurityLevel, TransportFlavour, Version, VersionInfo};

#[doc(hidden)]
pub trait Protocol: Sized + 'static {
    #[doc(hidden)]
    const CHANNEL: &'static str;
    #[doc(hidden)]
    const CHANNEL_ID: u32;
    const VERSION: Version;
    #[doc(hidden)]
    const VERSIONS: &'static [VersionInfo];
    #[doc(hidden)]
    const FLAVOURS: &'static [TransportFlavour];
    #[doc(hidden)]
    const HANDSHAKE: bool;
    const OPEN_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    const ACK_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    const REFUSAL_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    #[doc(hidden)]
    const SECURITY: SecurityLevel;
    #[doc(hidden)]
    const SIGNED: bool;
    #[doc(hidden)]
    const REQUIRES: Capabilities;
    type Open: 'static;
    type Ack: 'static;
    type Refusal: 'static;
}
