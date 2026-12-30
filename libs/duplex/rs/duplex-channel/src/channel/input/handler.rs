use std::time::Duration;

use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::frame::Control;

use crate::endpoint::DeferredInput;

pub(in crate::channel) struct InputHandler<'a> {
    pub(in crate::channel) apply_control: &'a dyn Fn(Control, Option<ConnectionId>, u8),
    pub(in crate::channel) defer: &'a dyn Fn(DeferredInput),
    pub(in crate::channel) record_activity: &'a dyn Fn(),
    pub(in crate::channel) close: &'a dyn Fn(ErrorCode),
    pub(in crate::channel) schedule_deadline: &'a dyn Fn(Duration),
}
