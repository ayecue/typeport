use super::Hook;
use crate::keys::HookKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HookId {
    hook: Hook,
    handle: HookKey,
}

impl HookId {
    pub(super) fn new(hook: Hook, handle: HookKey) -> Self {
        Self { hook, handle }
    }

    pub(super) fn hook(self) -> Hook {
        self.hook
    }

    pub(super) fn handle(self) -> HookKey {
        self.handle
    }
}
