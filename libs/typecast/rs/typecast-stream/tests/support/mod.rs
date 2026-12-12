use typecast_binary::LengthEnvelope;
use typecast_core::StreamError;
use typecast_stream::{OutboundRecord, RecordStream};

pub type BinaryStream = RecordStream<LengthEnvelope>;

pub const MAX_RECORD_BYTES: usize = BinaryStream::DEFAULT_MAX_RECORD_BYTES;

pub fn enclose_all(records: &[&[u8]]) -> Vec<u8> {
    let mut bytes = Vec::new();

    for record in records {
        let mut record = OutboundRecord::from(record.to_vec());

        BinaryStream::enclose(&mut record);
        bytes.extend_from_slice(record.as_slice());
    }

    bytes
}

pub fn collect_records(
    stream: &mut BinaryStream,
    bytes: &[u8],
) -> Result<Vec<Vec<u8>>, StreamError> {
    let mut records = Vec::new();

    stream.process(bytes, |record| records.push(record.as_slice().to_vec()))?;

    Ok(records)
}
