use std::marker::PhantomData;
use std::rc::Rc;

use duplex_channel::endpoint::InterceptOutcome;
use duplex_core::{ErrorCode, MessageSegment, Peer, Protocol, Role, Version, VersionInfo};
use typecast_core::Codec;

use super::{Migration, MigrationContext, MigrationStep, MigrationStepFactory};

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

    fn migrate_open(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        Migration::migrate_open(&self.0, payload, read_minor, write_minor)
    }

    fn migrate_ack(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        Migration::migrate_ack(&self.0, payload, read_minor, write_minor)
    }

    fn migrate_refusal(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        Migration::migrate_refusal(&self.0, payload, read_minor, write_minor)
    }

    fn intercept_message(&self, type_id: u32, body: &[u8], minor: u16) -> InterceptOutcome {
        Migration::intercept_message(&self.0, type_id, body, minor)
    }
}

pub(crate) struct PerConnectionStepFactory<F, M, C> {
    factory: F,
    _marker: PhantomData<fn() -> (M, C)>,
}

impl<F, M, C> PerConnectionStepFactory<F, M, C> {
    pub(crate) fn new(factory: F) -> Self {
        Self {
            factory,
            _marker: PhantomData,
        }
    }
}

impl<C: Codec, M: Migration<C>, F: Fn(&MigrationContext) -> M + 'static> MigrationStepFactory
    for PerConnectionStepFactory<F, M, C>
{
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

    fn instantiate(&self, context: MigrationContext) -> Rc<dyn MigrationStep> {
        Rc::new(CodecMigration::<M, C>::new((self.factory)(&context)))
    }
}

#[cfg(test)]
#[path = "tests/codec.rs"]
mod tests;
