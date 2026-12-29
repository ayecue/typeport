use typecast_binary::{BinaryReader, LengthEnvelope, Varuint};
use typecast_core::Envelope;
use typecast_stream::{OutboundRecord, RecordStream};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("invalid Duplex HTTP record")]
pub struct CodecError;

pub struct Records;

impl Records {
    pub const HEADER_BYTES: usize = LengthEnvelope::MAX_HEADER_BYTES;
    pub const HEARTBEAT: &'static [u8] = &[0];
    pub const MAX_LENGTH: usize = RecordStream::<LengthEnvelope>::DEFAULT_MAX_RECORD_BYTES;
    pub const MAX_PREFIX: usize = Self::HEADER_BYTES + Varuint::MAX_BYTES;

    /// Largest batch whose sequence and length prefix fit in `available` bytes.
    pub fn batch_capacity(sequence: u64, available: usize) -> usize {
        let available = available.min(Self::MAX_LENGTH + Self::HEADER_BYTES);
        let mut length = available.saturating_sub(Varuint::measure(available as u64));

        // Removing the prefix can move the length below a varuint boundary.
        if length + 1 + Varuint::measure((length + 1) as u64) <= available {
            length += 1;
        }

        length
            .min(Self::MAX_LENGTH)
            .saturating_sub(Varuint::measure(sequence))
    }

    pub fn enclose(batch: &mut OutboundRecord) -> Result<(), CodecError> {
        if batch.is_empty() || batch.len() > Self::MAX_LENGTH {
            return Err(CodecError);
        }

        RecordStream::<LengthEnvelope>::enclose(batch);

        Ok(())
    }

    /// Checks the retained footprint before modifying the buffer.
    pub fn append(
        output: &mut Vec<u8>,
        sequence: u64,
        batch: &[u8],
        available: usize,
    ) -> Result<usize, CodecError> {
        let length = Varuint::measure(sequence) + batch.len();

        if length > Self::MAX_LENGTH || length + Varuint::measure(length as u64) > available {
            return Err(CodecError);
        }

        output.extend_from_slice(Varuint::new(length as u64).as_bytes());
        output.extend_from_slice(Varuint::new(sequence).as_bytes());

        let start = output.len();

        output.extend_from_slice(batch);

        Ok(start)
    }

    pub fn take<'a>(input: &mut &'a [u8], limit: usize) -> Result<Option<&'a [u8]>, CodecError> {
        let Some(span) = LengthEnvelope::find_record(input, limit.min(Self::MAX_LENGTH))
            .map_err(|_| CodecError)?
        else {
            return Ok(None);
        };
        let record = &input[span.start..span.end];

        *input = &input[span.next..];

        Ok(Some(record))
    }

    pub fn decode(record: &[u8]) -> Result<(u64, &[u8]), CodecError> {
        let mut reader = BinaryReader::new(record);
        let sequence = reader.read_varuint().map_err(|_| CodecError)?;
        let batch = &record[reader.position()..];

        if sequence == 0 || batch.is_empty() {
            return Err(CodecError);
        }

        Ok((sequence, batch))
    }
}
