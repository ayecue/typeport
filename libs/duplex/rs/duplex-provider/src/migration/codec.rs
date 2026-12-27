use std::marker::PhantomData;

use duplex_core::{ErrorCode, MessageSegment, Peer, Protocol, Role, Version, VersionInfo};
use typecast_core::Codec;

use super::{Migration, MigrationStep};

pub(crate) struct CodecMigration<M, C>(M, PhantomData<fn() -> C>);

impl<M, C> CodecMigration<M, C> {
    pub(crate) fn new(migration: M) -> Self {
        Self(migration, PhantomData)
    }
}

impl<C: Codec, M: Migration<C>> MigrationStep for CodecMigration<M, C> {
    fn older_peer(&self) -> std::any::TypeId {
        std::any::TypeId::of::<M::Older>()
    }

    fn newer_peer(&self) -> std::any::TypeId {
        std::any::TypeId::of::<M::Newer>()
    }

    fn channel(&self) -> u32 {
        <M::Older as Peer>::Protocol::CHANNEL_ID
    }

    fn newer_channel(&self) -> u32 {
        <M::Newer as Peer>::Protocol::CHANNEL_ID
    }

    fn newer_major(&self) -> u16 {
        <M::Newer as Peer>::Protocol::VERSION.major
    }

    fn older_version(&self) -> Version {
        <<<M as Migration<C>>::Older as Peer>::Protocol as Protocol>::VERSION
    }

    fn versions(&self) -> &'static [VersionInfo] {
        <<<M as Migration<C>>::Older as Peer>::Protocol as Protocol>::VERSIONS
    }

    fn migrate(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        body: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<(u32, Vec<u8>), ErrorCode> {
        let mut reader = C::create_reader(body, read_minor, false);
        let mut writer = C::create_writer(Vec::new(), write_minor);
        let type_id = Migration::migrate(
            &self.0,
            segment,
            receiver,
            type_id,
            &mut reader,
            &mut writer,
        )?;

        C::verify_end(&reader).map_err(|_| ErrorCode::MalformedMessage)?;

        Ok((type_id, C::into_bytes(writer)))
    }

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32> {
        Migration::find_older_message(&self.0, receiver, type_id)
    }
}

#[cfg(test)]
#[path = "tests/codec.rs"]
mod tests;
