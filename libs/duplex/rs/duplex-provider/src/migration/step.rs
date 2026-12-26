use duplex_core::{ErrorCode, MessageSegment, Role, Version, VersionInfo};

/// One adjacent major conversion. Peer identities are never transmitted.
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
}
