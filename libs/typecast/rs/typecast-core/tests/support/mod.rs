pub mod envelope;

use typecast_core::{
    Append, BorrowDecode, Codec, CodecError, CodecFailure, Decode, Encode, StringLayout,
};
use typedef_core::{Validation, ValidationError};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum TestError {
    #[error("zero is refused")]
    Zero,
    #[error("end of input")]
    EndOfInput,
    #[error("{0} trailing bytes")]
    TrailingBytes(usize),
    #[error(transparent)]
    Validation(#[from] ValidationError),
}

impl CodecError for TestError {
    fn into_failure(self) -> CodecFailure {
        match self {
            Self::Zero => CodecFailure::Encode(self.to_string()),
            Self::EndOfInput | Self::TrailingBytes(_) => CodecFailure::Decode(self.to_string()),
            Self::Validation(error) => CodecFailure::Invalid(error),
        }
    }
}

pub struct TestWriter {
    pub bytes: Vec<u8>,
    minor: u16,
}

pub struct TestReader<'de> {
    pub bytes: &'de [u8],
    minor: u16,
    validates: bool,
}

impl<'de> TestReader<'de> {
    pub fn take(&mut self, count: usize) -> Result<&'de [u8], TestError> {
        let (slice, remainder) = self
            .bytes
            .split_at_checked(count)
            .ok_or(TestError::EndOfInput)?;

        self.bytes = remainder;

        Ok(slice)
    }
}

pub struct TestCodec;

impl Codec for TestCodec {
    type Error = TestError;
    type Reader<'de> = TestReader<'de>;
    type Writer = TestWriter;

    fn create_writer(bytes: Vec<u8>, minor: u16) -> Self::Writer {
        TestWriter { bytes, minor }
    }

    fn into_bytes(writer: Self::Writer) -> Vec<u8> {
        writer.bytes
    }

    fn create_reader(bytes: &[u8], minor: u16, validates: bool) -> Self::Reader<'_> {
        TestReader {
            bytes,
            minor,
            validates,
        }
    }

    fn verify_end(reader: &Self::Reader<'_>) -> Result<(), Self::Error> {
        if reader.bytes.is_empty() {
            Ok(())
        } else {
            Err(TestError::TrailingBytes(reader.bytes.len()))
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Byte(pub u8);

impl Encode<TestCodec> for Byte {
    fn encode(&self, writer: &mut TestWriter) -> Result<(), TestError> {
        writer.bytes.push(self.0);
        writer.bytes.extend_from_slice(&writer.minor.to_le_bytes());

        Ok(())
    }
}

impl Decode<TestCodec> for Byte {
    fn decode(reader: &mut TestReader<'_>) -> Result<Self, TestError> {
        let bytes = reader.take(3)?;

        Ok(Self(bytes[0]))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Settings {
    pub minor: u16,
    pub validates: bool,
}

impl Decode<TestCodec> for Settings {
    fn decode(reader: &mut TestReader<'_>) -> Result<Self, TestError> {
        Ok(Self {
            minor: reader.minor,
            validates: reader.validates,
        })
    }
}

pub struct StrictByte(pub u8);

impl Encode<TestCodec> for StrictByte {
    fn encode(&self, writer: &mut TestWriter) -> Result<(), TestError> {
        writer.bytes.push(self.0);

        if self.0 == 0 {
            return Err(TestError::Zero);
        }

        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct BorrowedPair<'de> {
    pub bytes: &'de [u8],
}

impl<'de> BorrowDecode<'de, TestCodec> for BorrowedPair<'de> {
    fn decode_ref(reader: &mut TestReader<'de>) -> Result<Self, TestError> {
        Ok(Self {
            bytes: reader.take(2)?,
        })
    }

    fn decode_ref_with_validation(
        reader: &mut TestReader<'de>,
        _: &Validation,
    ) -> Result<Self, TestError> {
        Self::decode_ref(reader)
    }
}

impl TestCodec {
    pub fn append_buffer<'a>(
        bytes: &'a mut Vec<u8>,
        limit: usize,
        overflow: &'a mut usize,
    ) -> Append<'a> {
        Append::new(bytes, limit, overflow, 7, &StringLayout::Utf8)
    }

    pub fn encode_with_append(value: &impl Encode<TestCodec>, limit: usize) -> (Vec<u8>, usize) {
        let mut bytes = Vec::new();
        let mut overflow = 0;

        value
            .encode_append(Self::append_buffer(&mut bytes, limit, &mut overflow))
            .expect("the value encodes");

        (bytes, overflow)
    }
}
