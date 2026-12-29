use std::ops::{Deref, DerefMut};

use typecast_binary::BinaryWriter;

use super::MessageKey;
use super::content::DECLARED_FAILURE;
use super::packed::{StreamItem, StreamPack};
use crate::codec::ViolationCodec;
use crate::definition::{ErrorCode, FrameKind, Requirement, Violation};
use crate::error::Error;
use crate::frame::{Control, MessageSegment, Rejection};

pub const MAX_PACKED_FRAME_BYTES: usize = 64 * 1024;

/// Standalone wire-frame encoder that writes complete frames directly into a [`BinaryWriter`].
pub struct FrameEncoder<'w> {
    writer: &'w mut BinaryWriter,
    minor: u16,
    last_frame_start: Option<usize>,
    limit: usize,
    frame_limit: Option<usize>,
}

impl<'w> FrameEncoder<'w> {
    pub fn new(writer: &'w mut BinaryWriter, minor: u16) -> Self {
        Self {
            writer,
            minor,
            last_frame_start: None,
            limit: usize::MAX,
            frame_limit: None,
        }
    }

    #[inline]
    fn with_frame_limit(writer: &'w mut BinaryWriter, minor: u16, limit: usize) -> Self {
        Self {
            writer,
            minor,
            last_frame_start: None,
            limit: usize::MAX,
            frame_limit: Some(limit),
        }
    }

    #[inline]
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
    }

    fn write_body(
        writer: &mut BinaryWriter,
        limit: usize,
        frame_limit: Option<usize>,
        write: impl FnOnce(&mut BinaryWriter) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let start = writer.len();
        // Bound both direct writes and isolated copies. The exact frame size is known
        // only after its reserved length prefix has been patched.
        let result = match frame_limit {
            Some(maximum) => writer.write_with_limit(limit.min(maximum), write),
            None => Ok(write(writer)),
        };
        let end = match result {
            Ok(result) => {
                result?;

                writer.len()
            }
            Err(end) => end,
        };

        if end - start > limit {
            return Err(Error::Invalid(Violation {
                path: Vec::new(),
                requirement: Requirement::Limit,
            }));
        }

        if frame_limit.is_some_and(|maximum| end - start > maximum) {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        Ok(())
    }

    pub fn last_frame_start(&self) -> Option<usize> {
        self.last_frame_start
    }

    pub fn write_raw(&mut self, kind: u8, payload: &[u8]) -> Result<(), Error> {
        let start = self.writer.len();

        self.writer.write_byte(kind);
        self.writer.write_length(payload.len())?;
        self.writer.write_raw(payload);
        self.last_frame_start = Some(start);

        Ok(())
    }

    pub fn write_message(
        &mut self,
        type_id: u32,
        id: Option<u32>,
        write: impl FnOnce(&mut BinaryWriter) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let (limit, frame_limit) = (self.limit, self.frame_limit);

        self.write_frame(FrameKind::Message, |writer| {
            let key = MessageKey {
                type_id,
                has_id: id.is_some(),
            };

            writer.write_u32(key.to_u32());
            if let Some(id) = id {
                writer.write_u32(id);
            }

            Self::write_body(writer, limit, frame_limit, write)
        })
    }

    #[inline]
    pub fn write_segment(
        &mut self,
        segment: MessageSegment,
        id: u32,
        write: impl FnOnce(&mut BinaryWriter) -> Result<(), Error>,
    ) -> Result<(), Error> {
        assert!(
            segment != MessageSegment::Message,
            "a message is written by `message`"
        );

        let kind = segment.frame_kind();
        let (limit, frame_limit) = (self.limit, self.frame_limit);

        self.write_frame(kind, |writer| {
            writer.write_u32(id);
            if segment == MessageSegment::Failure {
                writer.write_u32(DECLARED_FAILURE);
            }

            Self::write_body(writer, limit, frame_limit, write)
        })
    }

    /// Encodes 1..=`max_count` stream items into a single packed frame (downgrading to a single
    /// `ResponseItem` / `MessageItem` when `count == 1`).
    pub fn write_packed_items(
        &mut self,
        kind: FrameKind,
        id: u32,
        max_count: u16,
        step: impl FnMut(Option<&mut BinaryWriter>) -> Option<Result<(), Error>>,
    ) -> Result<(u16, Option<Error>), Error> {
        debug_assert!(matches!(
            kind,
            FrameKind::ResponseItem | FrameKind::MessageItem
        ));

        self.writer.set_minor(self.minor);

        let (count, frame_start, deferred_error) = StreamPack::write_bulk(
            self.writer,
            kind.byte(),
            id,
            max_count,
            self.limit,
            self.frame_limit,
            step,
        )?;

        if let Some(start) = frame_start {
            self.last_frame_start = Some(start);
        }

        Ok((count, deferred_error))
    }

    pub fn write_credit(&mut self, kind: FrameKind, id: u32, count: u32) -> Result<(), Error> {
        self.write_frame(kind, |writer| {
            writer.write_u32(id);
            writer.write_u32(count);

            Ok(())
        })
    }

    pub fn write_rejection(&mut self, id: u32, rejection: &Rejection) -> Result<(), Error> {
        self.write_frame(FrameKind::Failure, |writer| {
            writer.write_u32(id);
            writer.write_u32(u32::from(rejection.code()));

            match rejection {
                Rejection::Invalid(violation) => Ok(ViolationCodec::encode(violation, writer)?),
                Rejection::Code(_) => Ok(()),
            }
        })
    }

    pub fn write_cancel(&mut self, id: u32) -> Result<(), Error> {
        self.write_frame(FrameKind::Cancel, |writer| {
            writer.write_u32(id);

            Ok(())
        })
    }

    pub fn write_control(&mut self, control: &Control) -> Result<(), Error> {
        self.write_frame(control.kind(), |writer| control.write(writer))
    }

    fn write_frame(
        &mut self,
        kind: FrameKind,
        write: impl FnOnce(&mut BinaryWriter) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let start = self.writer.len();

        self.writer.set_minor(self.minor);
        self.writer.write_byte(kind.byte());

        let length = self.writer.reserve_length();
        let outcome =
            write(self.writer).and_then(|()| Ok(self.writer.finish_reserved_length(length)?));

        if outcome.is_err() {
            self.writer.truncate(start);
        } else {
            self.last_frame_start = Some(start);
        }

        outcome
    }
}

/// Outbox-scoped encoder that delegates standard frames to [`FrameEncoder`] and stages
/// packable stream items for the outbox's `StreamBuffer`.
pub struct OutboxEncoder<'w> {
    frames: FrameEncoder<'w>,
    frame_limit: usize,
    stream_item: Option<StreamItem>,
}

impl<'w> OutboxEncoder<'w> {
    #[inline]
    pub(crate) fn new(writer: &'w mut BinaryWriter, minor: u16, limit: usize) -> Self {
        Self {
            frames: FrameEncoder::with_frame_limit(writer, minor, limit),
            frame_limit: limit,
            stream_item: None,
        }
    }

    #[inline]
    pub(crate) fn stream_item(&self) -> Option<StreamItem> {
        self.stream_item
    }

    /// Encodes a packable stream item (`FrameKind::ResponseItem` / `FrameKind::MessageItem`)
    /// body without framing it yet so the outbox can stage it into its `StreamBuffer`.
    #[inline]
    pub fn write_stream_item(
        &mut self,
        kind: FrameKind,
        id: u32,
        write: impl FnOnce(&mut BinaryWriter) -> Result<(), Error>,
    ) -> Result<(), Error> {
        debug_assert!(matches!(
            kind,
            FrameKind::ResponseItem | FrameKind::MessageItem
        ));

        let start = self.frames.writer.len();
        let limit = self.frames.limit;

        self.frames.writer.set_minor(self.frames.minor);

        let write_result = self
            .frames
            .writer
            .write_with_limit(limit.min(self.frame_limit), write);

        if let Ok(Ok(())) = write_result {
            let body_len = self.frames.writer.len() - start;

            if body_len <= limit && StreamPack::single_frame_len(id, body_len) <= self.frame_limit {
                self.stream_item = Some(StreamItem {
                    kind: kind.byte(),
                    id,
                    body_len,
                });

                return Ok(());
            }

            return self.reject_item_limit(start, body_len);
        }

        Self::handle_item_write_error(self.frames.writer, start, start, limit, write_result)
    }

    #[cold]
    #[inline(never)]
    fn reject_item_limit(&mut self, start: usize, body_len: usize) -> Result<(), Error> {
        self.frames.writer.truncate(start);
        if body_len > self.frames.limit {
            return Err(StreamPack::limit_violation());
        }

        Err(Error::Rejection(ErrorCode::Overload))
    }

    #[cold]
    #[inline(never)]
    fn handle_item_write_error(
        writer: &mut BinaryWriter,
        start: usize,
        body_start: usize,
        limit: usize,
        write_result: Result<Result<(), Error>, usize>,
    ) -> Result<(), Error> {
        match write_result {
            Ok(Err(error)) => {
                writer.truncate(start);

                Err(error)
            }
            Err(end) => {
                let len = end - body_start;

                writer.truncate(start);
                if len > limit {
                    return Err(StreamPack::limit_violation());
                }

                Err(Error::Rejection(ErrorCode::Overload))
            }
            Ok(Ok(())) => unreachable!(),
        }
    }
}

impl<'w> Deref for OutboxEncoder<'w> {
    type Target = FrameEncoder<'w>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.frames
    }
}

impl DerefMut for OutboxEncoder<'_> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.frames
    }
}
