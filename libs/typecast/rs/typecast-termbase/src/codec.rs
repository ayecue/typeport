use typecast_core::Codec;

use crate::{DecodeFailure, Error, TermbaseReader, TermbaseWriter};

pub struct Termbase;

impl Termbase {
    pub const SEPARATOR: char = '|';
}

impl Codec for Termbase {
    type Error = Error;
    type Reader<'de> = TermbaseReader<'de>;
    type Writer = TermbaseWriter;

    fn create_writer(_: Vec<u8>, minor: u16) -> TermbaseWriter {
        let mut writer = TermbaseWriter::new();

        writer.set_minor(minor);

        writer
    }

    fn into_bytes(writer: TermbaseWriter) -> Vec<u8> {
        let values = writer.values().as_bytes();
        let buffer = writer.buffer().as_bytes();
        let mut bytes = Vec::with_capacity(values.len() + 1 + buffer.len());

        bytes.extend_from_slice(values);
        bytes.push(Self::SEPARATOR as u8);
        bytes.extend_from_slice(buffer);

        bytes
    }

    fn create_reader(bytes: &[u8], minor: u16, _: bool) -> TermbaseReader<'_> {
        let reader = match simdutf8::compat::from_utf8(bytes) {
            Ok(text) => match text.split_once(Self::SEPARATOR) {
                Some((values, buffer)) => TermbaseReader::new(values, buffer),
                None => TermbaseReader::from_failure(DecodeFailure::InputEnd),
            },
            Err(_) => TermbaseReader::from_failure(DecodeFailure::InvalidUtf8),
        };

        reader.with_minor(minor)
    }

    fn verify_end(reader: &TermbaseReader<'_>) -> Result<(), Error> {
        reader.verify_end()
    }
}
