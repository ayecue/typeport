use duplex_core::{ErrorCode, Role, Version};
use duplex_transport::frame::Control;

/// The channel retains the incoming route and never accepts a replacement destination.
#[derive(Clone, Copy)]
pub enum Input<'a> {
    Listen,
    Open {
        id: u32,
        core: Version,
        protocol: Version,
        fingerprint: u32,
        payload: &'a [u8],
    },
    Ack {
        id: u32,
        core: Version,
        protocol: Version,
        fingerprint: u32,
        deprecation: Option<&'a str>,
        payload: &'a [u8],
    },
    Refuse {
        id: u32,
        reason: ErrorCode,
        core: Version,
        protocol: Version,
        majors: &'a [u16],
        payload: &'a [u8],
    },
}

impl<'a> Input<'a> {
    /// Reads the controls that the remote peer of `role` can send before a session.
    pub(crate) fn from_control(control: &'a Control, role: Role) -> Option<Self> {
        match (role, control) {
            (
                Role::Provider,
                Control::Open {
                    id,
                    core,
                    protocol,
                    fingerprint,
                    payload,
                },
            ) => Some(Self::Open {
                id: *id,
                core: *core,
                protocol: *protocol,
                fingerprint: *fingerprint,
                payload,
            }),
            (Role::Client, Control::Listen) => Some(Self::Listen),
            (
                Role::Client,
                Control::Ack {
                    id,
                    core,
                    protocol,
                    fingerprint,
                    deprecation,
                    payload,
                    ..
                },
            ) => Some(Self::Ack {
                id: *id,
                core: *core,
                protocol: *protocol,
                fingerprint: *fingerprint,
                deprecation: deprecation.as_deref(),
                payload,
            }),
            (
                Role::Client,
                Control::Refuse {
                    id,
                    reason,
                    core,
                    protocol,
                    majors,
                    payload,
                },
            ) => Some(Self::Refuse {
                id: *id,
                reason: *reason,
                core: *core,
                protocol: *protocol,
                majors,
                payload,
            }),
            _ => None,
        }
    }
}

/// A policy may defer an input without changing its correlation ID.
pub struct DeferredInput {
    control: Control,
    core: u8,
}

impl DeferredInput {
    pub(crate) fn from_control(control: Control, core: u8, role: Role) -> Option<Self> {
        Input::from_control(&control, role)?;

        Some(Self { control, core })
    }

    pub(crate) fn control(&self) -> &Control {
        &self.control
    }

    pub(crate) fn core(&self) -> u8 {
        self.core
    }
}
