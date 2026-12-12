mod path;
mod session;

use std::marker::PhantomData;

pub(crate) use path::{MigrationPath, MigrationTable};
pub(crate) use session::{MessageWrite, MessageWriteBody, SegmentWrite, Session};
use typecast_core::Codec;

use crate::definition::{ErrorCode, Role, Version};
use crate::protocol::{MessageSegment, Peer, Protocol, VersionInfo};

#[doc(hidden)]
pub trait Migration<C: Codec>: 'static {
    type Older: Peer;
    type Newer: Peer;

    fn migrate(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        reader: &mut C::Reader<'_>,
        writer: &mut C::Writer,
    ) -> Result<u32, ErrorCode>;

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32>;
}

pub(crate) trait MigrationStep {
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

pub(crate) struct CodecMigration<M, C>(pub(crate) M, PhantomData<fn() -> C>);

impl<M, C> CodecMigration<M, C> {
    pub(crate) fn new(migration: M) -> Self {
        Self(migration, PhantomData)
    }
}

impl<C: Codec, M: Migration<C>> MigrationStep for CodecMigration<M, C> {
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
