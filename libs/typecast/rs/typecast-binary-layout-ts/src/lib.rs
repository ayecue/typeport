mod binary;
mod codec;

pub use binary::BinaryCodec;
pub use binary::member_builder::BinaryMemberBuilder;
pub use binary::statements::{
    BinaryStatementBuilder, ENCODE_ERROR, ENCODE_FAILURE, FieldBinding, Side,
};
pub use codec::BinaryLayoutCodec;

pub const BODY: &str = "body";
