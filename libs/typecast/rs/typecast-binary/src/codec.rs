use typecast_core::{Codec, CodecError, CodecFailure, StringLayout};

use crate::error::{EncodeFailure, Error};
use crate::{BinaryReader, BinaryWriter};

/// Positional binary encoding: fields after their flags, varints and zigzag integers.
pub struct Binary;

impl Codec for Binary {
    type Error = Error;
    type Reader<'de> = BinaryReader<'de>;
    type Writer = BinaryWriter;

    fn create_writer(bytes: Vec<u8>, minor: u16) -> BinaryWriter {
        let mut writer = BinaryWriter::from_vec(bytes);

        writer.set_minor(minor);

        writer
    }

    fn into_bytes(writer: BinaryWriter) -> Vec<u8> {
        writer.into_bytes()
    }

    fn create_reader(bytes: &[u8], minor: u16, validates: bool) -> BinaryReader<'_> {
        BinaryReader::new(bytes)
            .with_minor(minor)
            .with_validation(validates)
    }

    fn verify_end(reader: &BinaryReader<'_>) -> Result<(), Error> {
        reader.verify_end()
    }

    fn write_with_layout<T>(
        writer: &mut BinaryWriter,
        layout: &'static StringLayout,
        write: impl FnOnce(&mut BinaryWriter) -> T,
    ) -> T {
        writer.with_string_layout(layout, write)
    }

    fn read_with_layout<'de, T>(
        reader: &mut BinaryReader<'de>,
        layout: &'static StringLayout,
        read: impl FnOnce(&mut BinaryReader<'de>) -> T,
    ) -> T {
        reader.with_string_layout(layout, read)
    }
}

impl CodecError for Error {
    fn into_failure(self) -> CodecFailure {
        match self {
            Self::Encode(EncodeFailure::Unavailable) => CodecFailure::Unavailable,
            Self::Encode(failure) => CodecFailure::Encode(failure.to_string()),
            Self::Decode(failure) => CodecFailure::Decode(failure.to_string()),
            Self::Invalid(error) => CodecFailure::Invalid(error),
        }
    }
}
