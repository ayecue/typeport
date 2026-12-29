use super::{Encoding, SendDescription, SendSession, Urgency};
use crate::Bundle;

#[derive(Clone, Copy, Debug)]
pub struct SendContext {
    pub session: Option<SendSession>,
    pub message: u32,
    pub since: u16,
    pub validates: bool,
    pub declared_limit: usize,
    pub frame_limit: usize,
    pub default_bundle: Bundle,
    pub bundle: Option<Bundle>,
    pub urgency: Urgency,
}

impl SendContext {
    /// Ordered defaults for endpoints without a role strategy.
    pub fn describe_default(self) -> SendDescription {
        SendDescription {
            message: self.message,
            encoding: match self.session {
                None => Encoding::Pending,
                Some(target) if target.native => Encoding::Native,
                Some(_) => Encoding::Convert,
            },
            bundle: self.bundle.unwrap_or(self.default_bundle),
            urgency: if self.session.is_some() {
                self.urgency
            } else {
                Urgency::Ordinary
            },
            frame_limit: self.frame_limit,
            body_limit: if self.validates {
                self.declared_limit
            } else {
                usize::MAX
            },
        }
    }
}

#[cfg(test)]
#[path = "tests/context.rs"]
mod tests;
