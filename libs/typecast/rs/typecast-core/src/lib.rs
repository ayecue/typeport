mod codec;
mod envelope;
mod import_minor_mapping;

pub use codec::error::{CodecError, CodecFailure};
pub use codec::{
    Append, BorrowDecode, Codec, Decode, Encode, NEWEST_MINOR, StringLayout, ValidatedDecode,
    ValidatedEncode,
};
pub use envelope::error::StreamError;
pub use envelope::{Envelope, RecordSpan};
pub use import_minor_mapping::ImportMinorMapping;

/// Code generated for the runtime contract 0.1 refers to this constant, so a runtime without it fails to compile.
pub const GENERATED_CODE_0_1: () = ();
pub const GENERATED_CODE_0_6: () = ();
pub const GENERATED_CODE_1_0: () = ();
