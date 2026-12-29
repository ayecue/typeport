use std::time::Duration;

use typecast_core::StringLayout;

use crate::{ExchangeShape, MessageRequirementTable, Peer};

#[doc(hidden)]
pub trait Message {
    #[doc(hidden)]
    const ID: u32;
    #[doc(hidden)]
    const SINCE: u16;
    #[doc(hidden)]
    const TIMEOUT: Option<Duration> = None;
    #[doc(hidden)]
    const REQUIREMENTS: &'static MessageRequirementTable = &MessageRequirementTable::NONE;
    const MESSAGE_ITEM_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    const MESSAGE_END_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    const RESPONSE_START_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    const RESPONSE_ITEM_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    const RESPONSE_END_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    const FAILURE_LAYOUT: &'static StringLayout = &StringLayout::Utf8;
    type Sender: Peer;
    type Exchange: ExchangeShape;
}
