use std::ops::Range;

use typecast_binary::BinaryReader;

use super::MessageKey;
use crate::codec::ViolationCodec;
use crate::definition::{ErrorCode, FrameKind};
use crate::error::{DecodeFailure, Error};
use crate::frame::{Control, MessageSegment, Rejection};

pub(in crate::frame) const DECLARED_FAILURE: u32 = 0;

const _: () = assert!(size_of::<Frame>() <= 32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Message {
        type_id: u32,
        id: Option<u32>,
        body: Range<usize>,
    },
    Segment {
        segment: MessageSegment,
        id: u32,
        body: Range<usize>,
    },
    Items {
        for_message: bool,
        id: u32,
        count: u16,
        body: Range<usize>,
    },
    Rejection {
        id: u32,
        rejection: Rejection,
    },
    Credit {
        for_message: bool,
        id: u32,
        count: u32,
    },
    Cancel {
        id: u32,
    },
    Fragment {
        ends: bool,
        bytes: Range<usize>,
    },
    Control(Box<Control>),
}

impl Frame {
    pub fn kind_and_id(&self) -> (Option<FrameKind>, Option<u32>) {
        match self {
            Self::Message { id, .. } => (Some(FrameKind::Message), *id),
            Self::Segment { segment, id, .. } => (Some(segment.frame_kind()), Some(*id)),
            Self::Items {
                for_message, id, ..
            } => (
                Some(if *for_message {
                    FrameKind::MessageItems
                } else {
                    FrameKind::ResponseItems
                }),
                Some(*id),
            ),
            Self::Rejection { id, .. } => (Some(FrameKind::Failure), Some(*id)),
            _ => (None, None),
        }
    }

    pub(in crate::frame) fn read(
        core: u8,
        kind: FrameKind,
        payload: &mut BinaryReader<'_>,
        start: usize,
    ) -> Result<Self, Error> {
        let body = |payload: &BinaryReader<'_>| {
            let offset = start + payload.position();

            offset..offset + payload.unread_len()
        };
        let segment = |segment, payload: &mut BinaryReader<'_>| -> Result<Self, Error> {
            let id = payload.read_u32()?;

            Ok(Self::Segment {
                segment,
                id,
                body: body(payload),
            })
        };

        Ok(match kind {
            FrameKind::Message => {
                let MessageKey { type_id, has_id } = MessageKey::from_u32(payload.read_u32()?);
                let id = if has_id {
                    Some(payload.read_u32()?)
                } else {
                    None
                };

                Self::Message {
                    type_id,
                    id,
                    body: body(payload),
                }
            }
            FrameKind::ResponseEnd => segment(MessageSegment::ResponseEnd, payload)?,
            FrameKind::ResponseStart => segment(MessageSegment::ResponseStart, payload)?,
            FrameKind::ResponseItem => segment(MessageSegment::ResponseItem, payload)?,
            FrameKind::MessageItem => segment(MessageSegment::MessageItem, payload)?,
            FrameKind::ResponseItems | FrameKind::MessageItems => {
                let id = payload.read_u32()?;
                let count = u16::from_le_bytes(payload.read_array::<2>()?);

                if count == 0 {
                    return Err(Error::Decode(DecodeFailure::EmptyItemPack));
                }

                let items_range = body(payload);
                let mut check = BinaryReader::new(payload.take_all());

                for _ in 0..count {
                    let item_len = check.read_length()?;

                    check.take(item_len)?;
                }

                if check.unread_len() != 0 {
                    return Err(Error::Decode(DecodeFailure::MalformedItemPack));
                }

                Self::Items {
                    for_message: kind == FrameKind::MessageItems,
                    id,
                    count,
                    body: items_range,
                }
            }
            FrameKind::MessageEnd => segment(MessageSegment::MessageEnd, payload)?,
            FrameKind::Failure => {
                let id = payload.read_u32()?;

                match payload.read_u32()? {
                    DECLARED_FAILURE => Self::Segment {
                        segment: MessageSegment::Failure,
                        id,
                        body: body(payload),
                    },
                    code => Self::Rejection {
                        id,
                        rejection: match ErrorCode::try_from(code)
                            .map_err(|code| Error::Decode(DecodeFailure::UnknownErrorCode(code)))?
                        {
                            ErrorCode::Invalid => {
                                Rejection::Invalid(Box::new(ViolationCodec::decode(payload)?))
                            }
                            code => Rejection::Code(code),
                        },
                    },
                }
            }
            FrameKind::ResponseCredit | FrameKind::MessageCredit => Self::Credit {
                for_message: kind == FrameKind::MessageCredit,
                id: payload.read_u32()?,
                count: payload.read_u32()?,
            },
            FrameKind::Cancel => Self::Cancel {
                id: payload.read_u32()?,
            },
            FrameKind::Fragment => {
                let ends = payload.read_bool()?;

                Self::Fragment {
                    ends,
                    bytes: body(payload),
                }
            }
            FrameKind::Listen
            | FrameKind::Open
            | FrameKind::Ack
            | FrameKind::Refuse
            | FrameKind::Ping
            | FrameKind::Pong
            | FrameKind::Close => {
                Self::Control(Box::new(Control::read_for_core(core, kind, payload)?))
            }
        })
    }
}
