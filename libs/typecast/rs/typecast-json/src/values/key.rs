use crate::error::DecodeFailure;

pub trait JsonKey: Sized {
    fn decode_key(key: &str) -> Result<Self, DecodeFailure>;
}

impl JsonKey for String {
    fn decode_key(key: &str) -> Result<Self, DecodeFailure> {
        Ok(key.to_owned())
    }
}
