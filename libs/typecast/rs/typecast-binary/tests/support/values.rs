use std::collections::BTreeMap;

use typecast_binary::{Binary, Error};
use typecast_core::{Codec, Decode, Encode};

use super::declarations::{Level, LineLimits, Settings, Signal};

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
