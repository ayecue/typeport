use typecast_core::{Codec, Decode, Encode};
use typecast_termbase::{Error, Termbase, Unit};

pub fn encode<T: Encode<Termbase> + ?Sized>(value: &T) -> String {
    String::from_utf8(Termbase::to_bytes(value).expect("the test value encodes")).expect("text")
}

pub fn decode<T: Decode<Termbase>>(text: &str) -> Result<T, Error> {
    Termbase::from_bytes(text.as_bytes())
}

pub fn find_failure<T: Decode<Termbase> + std::fmt::Debug>(text: &str) -> String {
    decode::<T>(text).expect_err("a failure").to_string()
}

pub fn create_text(units: &[u16]) -> String {
    units.iter().map(|unit| Unit::to_char(*unit)).collect()
}
