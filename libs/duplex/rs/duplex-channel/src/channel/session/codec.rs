use duplex_core::definition::ErrorCode;
use duplex_transport::Error;
use duplex_transport::frame::{FrameEncoder, MessageSegment};

use super::{SegmentWrite, Session};
use crate::codec::{Body, Payload, RawPayload};
use crate::endpoint::SessionCodec;

impl Session {
    #[inline]
    pub(crate) fn write_segment(
        &self,
        frames: &mut FrameEncoder<'_>,
        segment: &SegmentWrite<'_>,
    ) -> Result<(), Error> {
        let Some(codec) = &self.codec else {
            return frames.write_segment(segment.segment, segment.id, |writer| {
                segment.value.encode_into(writer)
            });
        };

        self.write_segment_via_codec(&**codec, frames, segment)
    }

    #[cold]
    #[inline(never)]
    fn write_segment_via_codec(
        &self,
        codec: &dyn SessionCodec,
        frames: &mut FrameEncoder<'_>,
        segment: &SegmentWrite<'_>,
    ) -> Result<(), Error> {
        let chunk = codec.encode_segment(
            segment.segment,
            segment.type_id,
            &segment.value.encode_to_bytes()?,
            self.minor(),
        )?;

        frames.write_segment(segment.segment, segment.id, |writer| {
            RawPayload(&chunk).encode_into(writer)
        })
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
