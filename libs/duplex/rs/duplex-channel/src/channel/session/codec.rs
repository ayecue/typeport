use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_transport::Error;
use duplex_transport::frame::{MessageSegment, OutboxEncoder};
use typecast_binary::BinaryWriter;

use super::{SegmentWrite, Session};
use crate::codec::{Body, Payload, RawPayload};
use crate::endpoint::{InterceptOutcome, SessionCodec};

impl Session {
    #[inline]
    pub(crate) fn write_stream_item(
        &self,
        frames: &mut OutboxEncoder<'_>,
        kind: FrameKind,
        id: u32,
        type_id: u32,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        if self.packs_items() && self.codec.is_none() {
            return frames.write_stream_item(kind, id, |writer| value.encode_into(writer));
        }

        self.write_stream_item_slow(frames, kind, id, type_id, value)
    }

    #[cold]
    #[inline(never)]
    fn write_stream_item_slow(
        &self,
        frames: &mut OutboxEncoder<'_>,
        kind: FrameKind,
        id: u32,
        type_id: u32,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        let segment = SegmentWrite {
            segment: if kind == FrameKind::MessageItem {
                MessageSegment::MessageItem
            } else {
                MessageSegment::ResponseItem
            },
            id,
            type_id,
            value,
        };

        self.write_segment(frames, &segment)
    }

    #[inline]
    pub(crate) fn write_segment(
        &self,
        frames: &mut OutboxEncoder<'_>,
        segment: &SegmentWrite<'_>,
    ) -> Result<(), Error> {
        let Some(codec) = &self.codec else {
            if self.packs_items()
                && matches!(
                    segment.segment,
                    MessageSegment::ResponseItem | MessageSegment::MessageItem
                )
            {
                return frames.write_stream_item(
                    segment.segment.frame_kind(),
                    segment.id,
                    |writer| segment.value.encode_into(writer),
                );
            }

            return frames.write_segment(segment.segment, segment.id, |writer| {
                segment.value.encode_into(writer)
            });
        };

        self.write_segment_via_codec(&**codec, frames, segment)
    }

    #[inline]
    pub(crate) fn encode_segment_body(
        &self,
        segment: MessageSegment,
        type_id: u32,
        value: &dyn Payload,
        writer: &mut BinaryWriter,
    ) -> Result<(), Error> {
        let Some(codec) = &self.codec else {
            return value.encode_into(writer);
        };

        let chunk =
            codec.encode_segment(segment, type_id, &value.encode_to_bytes()?, self.minor())?;

        RawPayload(&chunk).encode_into(writer)
    }

    #[cold]
    #[inline(never)]
    fn write_segment_via_codec(
        &self,
        codec: &dyn SessionCodec,
        frames: &mut OutboxEncoder<'_>,
        segment: &SegmentWrite<'_>,
    ) -> Result<(), Error> {
        let chunk = codec.encode_segment(
            segment.segment,
            segment.type_id,
            &segment.value.encode_to_bytes()?,
            self.minor(),
        )?;

        if self.packs_items()
            && matches!(
                segment.segment,
                MessageSegment::ResponseItem | MessageSegment::MessageItem
            )
        {
            return frames.write_stream_item(segment.segment.frame_kind(), segment.id, |writer| {
                RawPayload(&chunk).encode_into(writer)
            });
        }

        frames.write_segment(segment.segment, segment.id, |writer| {
            RawPayload(&chunk).encode_into(writer)
        })
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn intercept_message(&self, type_id: u32, body: &Body) -> InterceptOutcome {
        let Some(codec) = &self.codec else {
            return InterceptOutcome::Pass;
        };

        codec.intercept_message(type_id, body.bytes(), body.minor())
    }

    #[inline]
    pub(crate) fn read_message(&self, type_id: u32, body: Body) -> Result<(u32, Body), ErrorCode> {
        let Some(codec) = &self.codec else {
            return Ok((type_id, body));
        };

        Self::read_message_via_codec(&**codec, type_id, &body)
    }

    #[cold]
    #[inline(never)]
    fn read_message_via_codec(
        codec: &dyn SessionCodec,
        type_id: u32,
        body: &Body,
    ) -> Result<(u32, Body), ErrorCode> {
        let (type_id, bytes) = codec.decode_message(type_id, body.bytes(), body.minor())?;

        Ok((type_id, Body::from_chunk(bytes)))
    }

    #[inline]
    pub(crate) fn read_segment(
        &self,
        segment: MessageSegment,
        type_id: u32,
        body: Body,
    ) -> Result<Body, Error> {
        let Some(codec) = &self.codec else {
            return Ok(body);
        };

        Self::read_segment_via_codec(&**codec, segment, type_id, &body)
    }

    #[cold]
    #[inline(never)]
    fn read_segment_via_codec(
        codec: &dyn SessionCodec,
        segment: MessageSegment,
        type_id: u32,
        body: &Body,
    ) -> Result<Body, Error> {
        codec
            .decode_segment(segment, type_id, body.bytes(), body.minor())
            .map(Body::from_chunk)
    }
}
