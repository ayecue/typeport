use duplex_channel::endpoint::InterceptOutcome;
use duplex_core::{ErrorCode, MessageSegment, Peer, ProviderSide, Role, Version};
use typecast_core::Codec;

/// Per-connection metadata passed when instantiating a stateful migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrationContext {
    pub older_version: Version,
    pub native_version: Version,
}

pub trait Migration<C: Codec>: 'static {
    type Older: Peer<Side = ProviderSide>;
    type Newer: Peer<Side = ProviderSide>;

    fn migrate(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        reader: &mut C::Reader<'_>,
        writer: &mut C::Writer,
    ) -> Result<u32, ErrorCode>;

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32>;

    /// Migrates an incoming `open` handshake payload from `Older` to `Newer`.
    /// Defaults to zero-copy passthrough.
    fn migrate_open(
        &self,
        payload: &[u8],
        _read_minor: u16,
        _write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        Ok(payload.to_vec())
    }

    /// Migrates an outgoing `ack` handshake payload from `Newer` to `Older`.
    /// Defaults to zero-copy passthrough.
    fn migrate_ack(
        &self,
        payload: &[u8],
        _read_minor: u16,
        _write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        Ok(payload.to_vec())
    }

    /// Migrates an outgoing `refuse` denial payload from `Newer` to `Older`.
    /// Defaults to zero-copy passthrough.
    fn migrate_refusal(
        &self,
        payload: &[u8],
        _read_minor: u16,
        _write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        Ok(payload.to_vec())
    }

    /// Optionally intercepts an incoming `Older` message before converting it to `Newer`.
    /// Defaults to [`InterceptOutcome::Pass`].
    fn intercept_message(&self, _type_id: u32, _body: &[u8], _minor: u16) -> InterceptOutcome {
        InterceptOutcome::Pass
    }
}
