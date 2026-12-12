use typecast_core::{Codec, CodecError, CodecFailure};

use crate::error::{EncodeFailure, Error};
use crate::{JsonReader, JsonWriter};

/// Compact JSON without newlines, so that [`crate::NewlineEnvelope`] can frame records.
pub struct Json;

impl Codec for Json {
    type Error = Error;
    type Reader<'de> = JsonReader<'de>;
    type Writer = JsonWriter;

    fn create_writer(bytes: Vec<u8>, minor: u16) -> JsonWriter {
        let mut writer = JsonWriter::from_vec(bytes);

        writer.set_minor(minor);

        writer
    }

    fn into_bytes(writer: JsonWriter) -> Vec<u8> {
        writer.into_bytes()
    }

    fn create_reader(bytes: &[u8], minor: u16, validates: bool) -> JsonReader<'_> {
        JsonReader::new(bytes)
            .with_minor(minor)
            .with_validation(validates)
    }

    fn verify_end(reader: &JsonReader<'_>) -> Result<(), Error> {
        reader.verify_end()
    }
}

impl CodecError for Error {
    fn into_failure(self) -> CodecFailure {
        match self {
            Self::Encode(EncodeFailure::Unavailable) => CodecFailure::Unavailable,
            Self::Encode(failure) => CodecFailure::Encode(failure.to_string()),
            error @ Self::Decode { .. } => CodecFailure::Decode(error.to_string()),
            Self::Invalid { error, .. } => CodecFailure::Invalid(error),
        }
    }
}
