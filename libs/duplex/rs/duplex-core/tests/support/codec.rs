use std::convert::Infallible;

use duplex_core::{Channel, ChannelOptions};
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{Add, Calculator, Log, LogRef};
use duplex_test_support::{Memory, MemoryQueue};
use typecast_binary::{Binary, BinaryReader, BinaryWriter, DecodeFailure, Error};
use typecast_core::{BorrowDecode, Codec, Decode, Encode, ValidatedDecode};
use typedef_core::Validation;

pub const MARKER: u8 = 0xa5;

pub struct MarkerCodec;

impl MarkerCodec {
    fn read_marker(reader: &mut BinaryReader<'_>) -> Result<(), Error> {
        match reader.read_byte()? {
            MARKER => Ok(()),
            _ => Err(Error::Decode(DecodeFailure::InvalidFlags)),
        }
    }

    pub fn create_pair() -> (
        Channel<User, Memory, Self>,
        Channel<Calculator, Memory, Self>,
        MemoryQueue,
    ) {
        let (user, calculator, queue) = Memory::create_transports();

        (
            Channel::new(&user, ChannelOptions::default()),
            Channel::new(&calculator, ChannelOptions::default()),
            queue,
        )
    }

    pub fn create_pair_with_binary_calculator() -> (
        Channel<User, Memory, Self>,
        Channel<Calculator, Memory, Binary>,
        MemoryQueue,
    ) {
        let (user, calculator, queue) = Memory::create_transports();

        (
            Channel::new(&user, ChannelOptions::default()),
            Channel::new(&calculator, ChannelOptions::default()),
            queue,
        )
    }
}

impl Codec for MarkerCodec {
    type Error = Error;
    type Reader<'de> = BinaryReader<'de>;
    type Writer = BinaryWriter;

    fn create_writer(bytes: Vec<u8>, minor: u16) -> BinaryWriter {
        Binary::create_writer(bytes, minor)
    }

    fn into_bytes(writer: BinaryWriter) -> Vec<u8> {
        Binary::into_bytes(writer)
    }

    fn create_reader(bytes: &[u8], minor: u16, validates: bool) -> BinaryReader<'_> {
        Binary::create_reader(bytes, minor, validates)
    }

    fn verify_end(reader: &BinaryReader<'_>) -> Result<(), Error> {
        Binary::verify_end(reader)
    }
}

macro_rules! marker_codec {
    ($($ty:ty),*) => {
        $(
            impl Encode<MarkerCodec> for $ty {
                fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
                    writer.write_byte(MARKER);

                    <Self as Encode<Binary>>::encode(self, writer)
                }
            }

            impl Decode<MarkerCodec> for $ty {
                fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
                    MarkerCodec::read_marker(reader)?;

                    <Self as Decode<Binary>>::decode(reader)
                }
            }

            impl ValidatedDecode<MarkerCodec> for $ty {
                fn decode_with_validation(reader: &mut BinaryReader<'_>, validation: &Validation) -> Result<Self, Error> {
                    MarkerCodec::read_marker(reader)?;

                    <Self as ValidatedDecode<Binary>>::decode_with_validation(reader, validation)
                }
            }
        )*
    };
}

marker_codec!(
    Add,
    Log<'static>,
    calculator_client::Add,
    calculator_client::Log<'static>,
    i64,
    (),
    Infallible
);

impl<'de> BorrowDecode<'de, MarkerCodec> for LogRef<'de> {
    fn decode_ref(reader: &mut BinaryReader<'de>) -> Result<Self, Error> {
        MarkerCodec::read_marker(reader)?;

        <Self as BorrowDecode<'de, Binary>>::decode_ref(reader)
    }

    fn decode_ref_with_validation(
        reader: &mut BinaryReader<'de>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        MarkerCodec::read_marker(reader)?;

        <Self as BorrowDecode<'de, Binary>>::decode_ref_with_validation(reader, validation)
    }
}
