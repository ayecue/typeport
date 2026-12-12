use super::path::MigrationPath;
use crate::channel::message::{Body, PendingBody};
use crate::codec::{Payload, RawPayload};
use crate::definition::{ErrorCode, Role, Version};
use crate::error::Error;
use crate::frame::FrameEncoder;
use crate::protocol::MessageSegment;

#[derive(Clone)]
pub(crate) struct Session {
    pub(crate) core: Version,
    pub(crate) protocol: Version,
    pub(crate) migration_path: Option<MigrationPath>,
}

pub(crate) struct MessageWrite<'a> {
    pub(crate) type_id: u32,
    pub(crate) id: Option<u32>,
    pub(crate) since: u16,
    pub(crate) body: MessageWriteBody<'a>,
}

pub(crate) enum MessageWriteBody<'a> {
    Value(&'a dyn Payload),
    PendingBody(&'a PendingBody, u16),
}

pub(crate) struct SegmentWrite<'a> {
    pub(crate) segment: MessageSegment,
    pub(crate) id: u32,
    pub(crate) type_id: u32,
    pub(crate) value: &'a dyn Payload,
}

impl Session {
    pub(crate) fn minor(&self) -> u16 {
        self.protocol.minor
    }

    #[inline]
    pub(crate) fn write_message(
        &self,
        frames: &mut FrameEncoder<'_>,
        message: &MessageWrite<'_>,
    ) -> Result<(), Error> {
        let Some(path) = &self.migration_path else {
            if message.since > self.minor() {
                return Err(Error::Unavailable);
            }

            return frames.write_message(message.type_id, message.id, |writer| {
                match message.body {
                    MessageWriteBody::Value(value) => value.encode_into(writer),
                    MessageWriteBody::PendingBody(pending_body, newest) => {
                        pending_body.write_body(writer, newest)
                    }
                }
            });
        };

        self.write_message_via_migration(path, frames, message)
    }

    #[cold]
    #[inline(never)]
    fn write_message_via_migration(
        &self,
        path: &MigrationPath,
        frames: &mut FrameEncoder<'_>,
        message: &MessageWrite<'_>,
    ) -> Result<(), Error> {
        let chunk;
        let bytes = match message.body {
            MessageWriteBody::Value(value) => {
                chunk = value.encode_to_bytes()?;

                &chunk
            }
            MessageWriteBody::PendingBody(pending_body, _) => &pending_body.body,
        };
        let (id, body) = path
            .migrate_down(
                MessageSegment::Message,
                Role::Client,
                message.type_id,
                bytes,
                self.minor(),
            )
            .map_err(Error::from_migration_code)?;

        frames.write_message(id, message.id, |writer| {
            RawPayload(&body).encode_into(writer)
        })
    }

    #[inline]
    pub(crate) fn write_segment(
        &self,
        frames: &mut FrameEncoder<'_>,
        segment: &SegmentWrite<'_>,
    ) -> Result<(), Error> {
        let Some(path) = &self.migration_path else {
            return frames.write_segment(segment.segment, segment.id, segment.value);
        };

        self.write_segment_via_migration(path, frames, segment)
    }

    #[cold]
    #[inline(never)]
    fn write_segment_via_migration(
        &self,
        path: &MigrationPath,
        frames: &mut FrameEncoder<'_>,
        segment: &SegmentWrite<'_>,
    ) -> Result<(), Error> {
        let (_, chunk) = path
            .migrate_down(
                segment.segment,
                Self::select_write_receiver(segment.segment),
                segment.type_id,
                &segment.value.encode_to_bytes()?,
                self.minor(),
            )
            .map_err(Error::from_migration_code)?;

        frames.write_segment(segment.segment, segment.id, &RawPayload(&chunk))
    }

    #[inline]
    pub(crate) fn read_message(&self, type_id: u32, body: Body) -> Result<(u32, Body), ErrorCode> {
        let Some(path) = &self.migration_path else {
            return Ok((type_id, body));
        };

        Self::read_message_via_migration(path, type_id, &body)
    }

    #[cold]
    #[inline(never)]
    fn read_message_via_migration(
        path: &MigrationPath,
        type_id: u32,
        body: &Body,
    ) -> Result<(u32, Body), ErrorCode> {
        let (type_id, bytes) = path.migrate_up(
            MessageSegment::Message,
            Role::Provider,
            type_id,
            body.bytes(),
            body.minor(),
        )?;

        Ok((type_id, Body::from_chunk(bytes)))
    }

    #[inline]
    pub(crate) fn read_segment(
        &self,
        segment: MessageSegment,
        type_id: u32,
        body: Body,
    ) -> Result<Body, Error> {
        let Some(path) = &self.migration_path else {
            return Ok(body);
        };

        Self::read_segment_via_migration(path, segment, type_id, &body)
    }

    #[cold]
    #[inline(never)]
    fn read_segment_via_migration(
        path: &MigrationPath,
        segment: MessageSegment,
        type_id: u32,
        body: &Body,
    ) -> Result<Body, Error> {
        let receiver = Self::select_read_receiver(segment);
        let type_id = if segment.is_response() {
            path.find_oldest(receiver, type_id)
                .map_err(Error::from_migration_code)?
        } else {
            type_id
        };

        path.migrate_up(segment, receiver, type_id, body.bytes(), body.minor())
            .map(|(_, bytes)| Body::from_chunk(bytes))
            .map_err(Error::from_migration_code)
    }

    fn select_write_receiver(segment: MessageSegment) -> Role {
        if segment.is_response() {
            Role::Provider
        } else {
            Role::Client
        }
    }

    fn select_read_receiver(segment: MessageSegment) -> Role {
        if segment.is_response() {
            Role::Client
        } else {
            Role::Provider
        }
    }
}
