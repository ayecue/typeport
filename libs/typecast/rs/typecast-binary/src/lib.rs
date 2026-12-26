mod codec;
mod encoding;
mod envelope;
mod error;
mod read;
mod values;
mod write;

pub use codec::Binary;
pub use encoding::varint::{CONTINUATION, PAYLOAD, Varuint};
pub use envelope::length_envelope::LengthEnvelope;
pub use error::{DecodeFailure, EncodeFailure, Error};
pub use read::reader::BinaryReader;
#[doc(hidden)]
pub use write::append::BinaryOutput;
pub use write::writer::BinaryWriter;

/// Code generated for the runtime contract 0.1 refers to this constant, so a runtime without it fails to compile.
pub const GENERATED_CODE_0_1: () = ();
pub const GENERATED_CODE_0_6: () = ();
pub const GENERATED_CODE_1_0: () = ();
