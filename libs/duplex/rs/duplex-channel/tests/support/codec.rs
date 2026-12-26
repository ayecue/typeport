use std::convert::Infallible;

use duplex_channel::ChannelOptions;
use duplex_client::ClientChannel;
use duplex_core::{Message, NoResponse};
use duplex_provider::ProviderChannel;
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{Add, Calculator, Log, LogRef};
use duplex_test_support::{Memory, MemoryQueue};
use typecast_binary::{Binary, BinaryReader, BinaryWriter, DecodeFailure, Error};
use typecast_core::{Append, BorrowDecode, Codec, Decode, Encode, ValidatedDecode};
use typedef_core::{Validatable, Validation, ValidationError};

use super::CalculatorFixture;

pub const MARKER: u8 = 0xa5;

// Compile the generated parent against a hand-written imported schema.
#[rustfmt::skip]
#[path = "../../../duplex-test-support/src/fixtures/measure/provider.generated.rs"]
mod measure;

pub mod units {
    use typecast_binary::{
        Binary, BinaryReader, BinaryWriter, DecodeFailure, EncodeFailure, Error,
    };
    use typecast_core::{Decode, Encode};
    use typedef_core::{AsValueRef, ValueRef};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Length {
        Unavailable,
        Panic,
    }

    impl AsValueRef for Length {
        fn as_value_ref(&self) -> ValueRef<'_> {
            false.as_value_ref()
        }
    }

    impl Encode<Binary> for Length {
        fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
            assert_eq!(writer.minor(), 1);
            assert_eq!(writer.replace_bytes(vec![0; 128]), [0_u8; 0]);

            match self {
                Self::Unavailable => Err(Error::Encode(EncodeFailure::Unavailable)),
                Self::Panic => panic!("import failed"),
            }
        }
    }

    impl Decode<Binary> for Length {
        fn decode(_: &mut BinaryReader<'_>) -> Result<Self, Error> {
            Err(Error::Decode(DecodeFailure::Uninhabited))
        }
    }
}

pub struct MarkerCodec;
pub struct MarkerWriter(BinaryWriter);

impl MarkerCodec {
    fn read_marker(reader: &mut BinaryReader<'_>) -> Result<(), Error> {
        match reader.read_byte()? {
            MARKER => Ok(()),
            _ => Err(Error::Decode(DecodeFailure::InvalidFlags)),
        }
    }

    pub fn create_pair() -> (
        ClientChannel<User, Memory, Self>,
        ProviderChannel<Calculator, Memory, Self>,
        MemoryQueue,
    ) {
        Self::create_pair_with_options(ChannelOptions::default())
    }

    pub fn create_pair_with_options(
        options: ChannelOptions,
    ) -> (
        ClientChannel<User, Memory, Self>,
        ProviderChannel<Calculator, Memory, Self>,
        MemoryQueue,
    ) {
        let (user, calculator, queue) = Memory::create_transports();

        (
            duplex_client::Client::new(&user, options)
                .connect()
                .unwrap(),
            duplex_provider::Provider::new(&calculator, ChannelOptions::default())
                .listen()
                .unwrap(),
            queue,
        )
    }

    pub fn create_pair_with_binary_calculator() -> (
        ClientChannel<User, Memory, Self>,
        ProviderChannel<Calculator, Memory, Binary>,
        MemoryQueue,
    ) {
        let (user, calculator, queue) = Memory::create_transports();

        (
            duplex_client::Client::new(&user, ChannelOptions::default())
                .connect()
                .unwrap(),
            duplex_provider::Provider::new(&calculator, ChannelOptions::default())
                .listen()
                .unwrap(),
            queue,
        )
    }
}

impl Codec for MarkerCodec {
    type Error = Error;
    type Reader<'de> = BinaryReader<'de>;
    type Writer = MarkerWriter;

    fn create_writer(bytes: Vec<u8>, minor: u16) -> MarkerWriter {
        assert_eq!(bytes, [0_u8; 0]);

        MarkerWriter(Binary::create_writer(bytes, minor))
    }

    fn into_bytes(writer: MarkerWriter) -> Vec<u8> {
        Binary::into_bytes(writer.0)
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
                fn encode(&self, writer: &mut MarkerWriter) -> Result<(), Error> {
                    writer.0.write_byte(MARKER);

                    <Self as Encode<Binary>>::encode(self, &mut writer.0)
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

pub struct UnwindingLog(pub ClientChannel<User, Memory>);

impl Message for UnwindingLog {
    type Exchange = NoResponse;
    type Sender = User;

    const ID: u32 = calculator_client::Log::ID;
    const SINCE: u16 = calculator_client::Log::SINCE;
}

impl Validatable for UnwindingLog {
    fn validate(&self, _: &Validation) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl Encode<Binary> for UnwindingLog {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        self.0
            .send(&CalculatorFixture::create_log("nested"))
            .unwrap();

        let prefix = writer.replace_bytes(vec![0; 128]);

        assert_eq!(prefix, [0_u8; 0]);
        panic!("binary encoder failed");
    }
}

impl Decode<Binary> for UnwindingLog {
    fn decode(_: &mut BinaryReader<'_>) -> Result<Self, Error> {
        Err(Error::Decode(DecodeFailure::Uninhabited))
    }
}

pub struct AppendLog(pub ClientChannel<User, Memory>, pub units::Length);

impl Message for AppendLog {
    type Exchange = NoResponse;
    type Sender = User;

    const ID: u32 = calculator_client::Log::ID;
    const SINCE: u16 = calculator_client::Log::SINCE;
}

impl Validatable for AppendLog {
    fn validate(&self, _: &Validation) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl Encode<Binary> for AppendLog {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.append(self)
    }

    fn encode_append(&self, mut output: Append<'_>) -> Result<(), Error> {
        output.write_raw(&[0; 16]);
        self.0
            .send(&CalculatorFixture::create_log("nested"))
            .unwrap();

        let parent = measure::Normalize { length: self.1 };

        vec![Some(parent)].encode_append(output)
    }
}

impl Decode<Binary> for AppendLog {
    fn decode(_: &mut BinaryReader<'_>) -> Result<Self, Error> {
        Err(Error::Decode(DecodeFailure::Uninhabited))
    }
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
