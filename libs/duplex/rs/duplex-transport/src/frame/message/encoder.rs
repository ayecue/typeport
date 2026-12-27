use typecast_binary::BinaryWriter;

use super::MessageKey;
use super::content::DECLARED_FAILURE;
use crate::codec::ViolationCodec;
use crate::definition::{ErrorCode, FrameKind, Requirement, Violation};
use crate::error::Error;
use crate::frame::{Control, MessageSegment, Rejection};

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

    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
    }

    pub(crate) fn set_frame_limit(&mut self, limit: usize) {
        self.frame_limit = Some(limit);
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
