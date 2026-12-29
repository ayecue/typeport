use std::rc::Rc;

use duplex_channel::endpoint::InterceptOutcome;
use duplex_core::{ErrorCode, MessageSegment, Role, Version, VersionInfo};

use super::MigrationContext;

/// One major conversion step (adjacent or direct multi-major jump).
pub(crate) trait MigrationStep {
    fn older_peer(&self) -> std::any::TypeId;
    fn newer_peer(&self) -> std::any::TypeId;
    fn channel(&self) -> u32;
    fn newer_channel(&self) -> u32;
    fn newer_major(&self) -> u16;
    fn older_version(&self) -> Version;
    fn versions(&self) -> &'static [VersionInfo];
    fn migrate(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        body: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<(u32, Vec<u8>), ErrorCode>;

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32>;

    fn migrate_open(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode>;

    fn migrate_ack(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode>;

    fn migrate_refusal(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode>;

    fn intercept_message(&self, type_id: u32, body: &[u8], minor: u16) -> InterceptOutcome;
}

/// Produces a [`MigrationStep`] for each migrated connection (shared or per-connection).
pub(crate) trait MigrationStepFactory {
    fn older_peer(&self) -> std::any::TypeId;
    fn newer_peer(&self) -> std::any::TypeId;
    fn channel(&self) -> u32;
    fn newer_channel(&self) -> u32;
    fn newer_major(&self) -> u16;
    fn older_version(&self) -> Version;
    fn versions(&self) -> &'static [VersionInfo];
    fn instantiate(&self, context: MigrationContext) -> Rc<dyn MigrationStep>;
}

pub(crate) struct SharedStepFactory(Rc<dyn MigrationStep>);

impl SharedStepFactory {
    pub(crate) fn new(step: Rc<dyn MigrationStep>) -> Self {
        Self(step)
    }
}

impl MigrationStepFactory for SharedStepFactory {
    fn older_peer(&self) -> std::any::TypeId {
        self.0.older_peer()
    }

    fn newer_peer(&self) -> std::any::TypeId {
        self.0.newer_peer()
    }

    fn channel(&self) -> u32 {
        self.0.channel()
    }

    fn newer_channel(&self) -> u32 {
        self.0.newer_channel()
    }

    fn newer_major(&self) -> u16 {
        self.0.newer_major()
    }

    fn older_version(&self) -> Version {
        self.0.older_version()
    }

    fn versions(&self) -> &'static [VersionInfo] {
        self.0.versions()
    }

    fn instantiate(&self, _context: MigrationContext) -> Rc<dyn MigrationStep> {
        Rc::clone(&self.0)
    }
}
