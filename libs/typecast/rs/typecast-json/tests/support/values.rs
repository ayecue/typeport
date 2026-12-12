use std::collections::BTreeMap;

use typecast_core::{Codec, Decode, Encode, NEWEST_MINOR, ValidatedDecode};
use typecast_json::{Error, Json};
use typedef_core::Validation;

use super::declarations::{Level, LineLimits, Settings, Signal};

pub fn encode<T: Encode<Json> + ?Sized>(value: &T) -> String {
    String::from_utf8(Json::to_bytes(value).expect("the test value encodes"))
        .expect("JSON is UTF-8")
}

pub fn decode<T: Decode<Json>>(text: &str) -> Result<T, Error> {
    Json::from_bytes(text.as_bytes())
}

pub fn decode_with_validation<T: ValidatedDecode<Json>>(text: &str) -> Result<T, Error> {
    let mut reader = Json::create_reader(text.as_bytes(), NEWEST_MINOR, true);

    T::decode_with_validation(&mut reader, &Validation::Any)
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
