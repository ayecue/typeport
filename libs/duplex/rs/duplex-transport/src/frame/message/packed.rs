use typecast_binary::{BinaryWriter, Varuint};

use super::MAX_PACKED_FRAME_BYTES;
use crate::definition::{ErrorCode, FrameKind, Requirement, Violation};
use crate::error::Error;

/// Metadata for a single stream item body encoded at `start..start + body_len`
/// awaiting commit into the outbox's temporary stream buffer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StreamItem {
    pub(crate) kind: u8,
    pub(crate) id: u32,
    pub(crate) body_len: usize,
}

enum NextAppend {
    Appended,
    Empty,
    Full,
}

/// Stateless wire helpers for packed stream item frames.
pub(crate) struct StreamPack;

impl StreamPack {
    #[inline]
    pub(crate) fn bulk_frame_kind(item_kind: u8) -> u8 {
        if item_kind == FrameKind::MessageItem.byte() {
            FrameKind::MessageItems.byte()
        } else {
            FrameKind::ResponseItems.byte()
        }
    }

    #[inline]
    pub(crate) fn single_frame_len(id: u32, body_len: usize) -> usize {
        let payload = Varuint::measure(u64::from(id)) + body_len;

        1 + Varuint::measure(payload as u64) + payload
    }

    #[inline]
    pub(crate) fn bulk_frame_len(id: u32, payload_bytes: usize) -> usize {
        let payload = Varuint::measure(u64::from(id)) + 2 + payload_bytes;

        1 + Varuint::measure(payload as u64) + payload
    }

    /// Encodes 1..=`max_count` stream items into a single packed frame (downgrading to a single
    /// `ResponseItem` / `MessageItem` when `count == 1`).
    pub(crate) fn write_bulk(
        writer: &mut BinaryWriter,
        item_kind: u8,
        id: u32,
        max_count: u16,
        limit: usize,
        frame_limit: Option<usize>,
        mut step: impl FnMut(Option<&mut BinaryWriter>) -> Option<Result<(), Error>>,
    ) -> Result<(u16, Option<usize>, Option<Error>), Error> {
        if max_count == 0 {
            return Ok((0, None, None));
        }

        let pack_cap = frame_limit.map_or(MAX_PACKED_FRAME_BYTES, |max| {
            max.min(MAX_PACKED_FRAME_BYTES)
        });
        let packed_kind = Self::bulk_frame_kind(item_kind);
        let frame_start = writer.len();

        writer.write_byte(packed_kind);

        let length_offset = writer.reserve_one_byte_length();

        debug_assert_eq!(length_offset, frame_start + 1);
        writer.write_u32(id);

        let count_offset = writer.len();

        writer.write_raw(&0u16.to_le_bytes());

        let mut count = 0u16;
        let mut first_body_len = 0usize;
        let mut deferred_error = None;

        while count < max_count {
            match Self::try_append_bulk_item(
                writer,
                frame_start,
                count,
                pack_cap,
                limit,
                frame_limit,
                |writer| step(Some(writer)),
            ) {
                Ok((NextAppend::Appended, body_len, total)) => {
                    let _ = step(None);

                    if count == 0 {
                        first_body_len = body_len;
                    }

                    count += 1;
                    if total >= pack_cap || count == u16::MAX {
                        break;
                    }
                }
                Ok((NextAppend::Empty | NextAppend::Full, _, _)) => break,
                Err(error) => {
                    if count == 0 {
                        writer.truncate(frame_start);

                        return Err(error);
                    }

                    deferred_error = Some(error);
                    break;
                }
            }
        }

        if count == 0 {
            writer.truncate(frame_start);

            return Ok((0, None, deferred_error));
        }

        if count == 1 {
            let item_len_bytes = Varuint::measure(first_body_len as u64);
            let body_src = count_offset + 2 + item_len_bytes;
            let bytes = writer.bytes_mut();

            bytes[frame_start] = item_kind;
            bytes.copy_within(body_src..body_src + first_body_len, count_offset);
            writer.truncate(count_offset + first_body_len);
        } else {
            writer.bytes_mut()[count_offset..count_offset + 2]
                .copy_from_slice(&count.to_le_bytes());
        }

        if let Err(error) = writer.finish_one_byte_length(length_offset) {
            writer.truncate(frame_start);

            return Err(error.into());
        }

        Ok((count, Some(frame_start), deferred_error))
    }

    fn try_append_bulk_item(
        writer: &mut BinaryWriter,
        frame_start: usize,
        count: u16,
        pack_cap: usize,
        limit: usize,
        frame_limit: Option<usize>,
        mut write_next: impl FnMut(&mut BinaryWriter) -> Option<Result<(), Error>>,
    ) -> Result<(NextAppend, usize, usize), Error> {
        let item_start = writer.len();
        let item_len_offset = writer.reserve_one_byte_length();
        let body_start = writer.len();
        let remaining_pack = if count == 0 {
            None
        } else {
            let used = item_start - frame_start;
            let Some(available_bytes) = pack_cap.checked_sub(used + 4) else {
                writer.truncate(item_start);

                return Ok((NextAppend::Full, 0, 0));
            };

            Some(available_bytes)
        };
        let item_frame_limit = match (frame_limit, remaining_pack) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let max_item_write = item_frame_limit.map_or(limit, |max| limit.min(max));
        let mut item_present = false;
        let write_result = if item_frame_limit.is_some() || limit != usize::MAX {
            writer.write_with_limit(max_item_write, |writer| match write_next(writer) {
                None => Ok(()),
                Some(result) => {
                    item_present = true;

                    result
                }
            })
        } else {
            Ok(match write_next(writer) {
                None => Ok(()),
                Some(result) => {
                    item_present = true;

                    result
                }
            })
        };

        if !item_present && matches!(write_result, Ok(Ok(()))) {
            writer.truncate(item_start);

            return Ok((NextAppend::Empty, 0, 0));
        }

        let body_len = match write_result {
            Ok(Ok(())) => {
                let len = writer.len() - body_start;

                if len > limit {
                    writer.truncate(item_start);

                    return Err(Self::limit_violation());
                }

                if count == 0 && frame_limit.is_some_and(|max| len > max) {
                    writer.truncate(item_start);

                    return Err(Error::Rejection(ErrorCode::Overload));
                }

                len
            }
            Ok(Err(error)) => {
                writer.truncate(item_start);

                return Err(error);
            }
            Err(end) => {
                let len = end - body_start;

                writer.truncate(item_start);
                if len > limit {
                    return Err(Self::limit_violation());
                }

                if count >= 1 && remaining_pack.is_some() {
                    return Ok((NextAppend::Full, 0, 0));
                }

                return Err(Error::Rejection(ErrorCode::Overload));
            }
        };

        let item_len_bytes = Varuint::measure(body_len as u64);
        let payload_after_item = (writer.len() - (frame_start + 2)) + (item_len_bytes - 1);
        let total_after_item = 1 + Varuint::measure(payload_after_item as u64) + payload_after_item;

        if count >= 1 && total_after_item > pack_cap {
            writer.truncate(item_start);

            return Ok((NextAppend::Full, 0, 0));
        }

        if let Err(error) = writer.finish_one_byte_length(item_len_offset) {
            writer.truncate(item_start);

            return Err(error.into());
        }

        Ok((NextAppend::Appended, body_len, total_after_item))
    }

    #[cold]
    pub(crate) fn limit_violation() -> Error {
        Error::Invalid(Violation {
            path: Vec::new(),
            requirement: Requirement::Limit,
        })
    }
}
