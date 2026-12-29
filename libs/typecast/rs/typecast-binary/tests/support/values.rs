use std::collections::BTreeMap;

use typecast_binary::{Binary, BinaryWriter, EncodeFailure, Error};
use typecast_core::{Append, Codec, Decode, Encode, StringLayout};

use super::declarations::{Level, LineLimits, Settings, Signal};

pub enum FailingValue {
    Unavailable,
    Panic,
    Overflow,
}

impl Encode<Binary> for FailingValue {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.append(self)
    }

    fn encode_append(&self, mut output: Append<'_>) -> Result<(), Error> {
        assert_eq!(output.minor(), 7);
        assert!(matches!(output.layout(), StringLayout::Utf16Le));
        output.write_zeroes(128).unwrap().fill(42);

        let mut writer = BinaryWriter::start_append(output);

        writer.write_at_minor(1, |writer| {
            assert_eq!(writer.minor(), 1);
            writer.write_value("a")?;

            match self {
                Self::Unavailable => Err(Error::Encode(EncodeFailure::Unavailable)),
                Self::Panic => panic!("append failed"),
                Self::Overflow => {
                    writer.write_raw(&[0; 512]);

                    panic!("overflow")
                }
            }
        })
    }
}

pub fn encode<T: Encode<Binary> + ?Sized>(value: &T) -> Vec<u8> {
    Binary::to_bytes(value).expect("the test value encodes")
}

pub fn decode<T: Decode<Binary>>(bytes: &[u8]) -> Result<T, Error> {
    Binary::from_bytes(bytes)
}

pub fn create_settings() -> Settings {
    Settings {
        level: Some(Level::Warning),
        signal: Signal::Hang,
        levels: BTreeMap::from([(Level::Info, Signal::Hang), (Level::Error, Signal::Kill)]),
        aliases: Some(BTreeMap::from([("ls".to_owned(), vec!["dir".to_owned()])])),
        line_limits: Some(LineLimits {
            text_per_line: 80,
            tags_per_line: Some(12),
        }),
        ratio: -0.25,
        ..Settings::default()
    }
}
