use duplex_core::{ConnectionId, Peer, Protocol};
use duplex_strategy::{Encoding, SendDescription};
use duplex_transport::Error;
use duplex_transport::endpoint::FrameSettings;
use duplex_transport::frame::FrameEncoder;

use super::Session;
use crate::codec::{Payload, PendingBody, RawPayload};
use crate::endpoint::SessionCodec;

#[derive(Clone, Copy)]
pub(crate) enum MessageWriteBody<'a> {
    Value(&'a dyn Payload),
    PendingBody(&'a PendingBody, u16),
}

pub(in crate::channel) struct MessageWrite<'a> {
    description: SendDescription,
    minor: u16,
    codec: Option<&'a dyn SessionCodec>,
}

impl<'a> MessageWrite<'a> {
    pub(in crate::channel) fn bind<P: Peer>(
        session: &'a Session,
        description: SendDescription,
        since: u16,
    ) -> Result<Self, Error> {
        let codec = match description.encoding {
            Encoding::Native
                if session.is_native()
                    && session.protocol.major == P::Protocol::VERSION.major
                    && since <= session.minor() =>
            {
                None
            }
            Encoding::Convert => Some(session.codec.as_deref().ok_or(Error::Unavailable)?),
            _ => return Err(Error::Unavailable),
        };

        Ok(Self {
            description,
            minor: session.minor(),
            codec,
        })
    }

    pub(in crate::channel) fn frame_settings(&self, connection: ConnectionId) -> FrameSettings {
        FrameSettings {
            connection: Some(connection),
            bundle: self.description.bundle,
            minor: self.minor,
            limit: self.description.frame_limit,
        }
    }

    #[inline]
    pub(in crate::channel) fn write(
        &self,
        frames: &mut FrameEncoder<'_>,
        id: Option<u32>,
        body: MessageWriteBody<'_>,
    ) -> Result<(), Error> {
        frames.set_limit(self.description.body_limit);
        if let Some(codec) = self.codec {
            return self.write_with_codec(codec, frames, id, body);
        }

        frames.write_message(self.description.message, id, |writer| match body {
            MessageWriteBody::Value(value) => value.encode_into(writer),
            MessageWriteBody::PendingBody(pending_body, newest) => {
                pending_body.write_body(writer, newest)
            }
        })
    }

    #[cold]
    #[inline(never)]
    fn write_with_codec(
        &self,
        codec: &dyn SessionCodec,
        frames: &mut FrameEncoder<'_>,
        id: Option<u32>,
        body: MessageWriteBody<'_>,
    ) -> Result<(), Error> {
        let chunk;
        let bytes = match body {
            MessageWriteBody::Value(value) => {
                chunk = value.encode_to_bytes()?;

                &chunk
            }
            MessageWriteBody::PendingBody(pending_body, _) => &pending_body.body,
        };
        let (type_id, body) = codec.encode_message(self.description.message, bytes, self.minor)?;

        frames.write_message(type_id, id, |writer| RawPayload(&body).encode_into(writer))
    }
}
