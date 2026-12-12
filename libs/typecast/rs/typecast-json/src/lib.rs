//! JSON uses camelCase fields, strings for 64-bit integers, base64 bytes, and names for members and variants.

mod codec;
mod envelope;
mod error;
mod read;
mod values;
mod write;

pub use codec::Json;
pub use envelope::newline_envelope::NewlineEnvelope;
pub use error::{DecodeFailure, EncodeFailure, Error, Location};
pub use read::reader::{JsonOffset, JsonReader};
pub use values::key::JsonKey;
pub use values::structs::JsonStruct;
pub use write::writer::JsonWriter;

/// Code generated for the runtime contract 0.1 refers to this constant, so a runtime without it fails to compile.
pub const GENERATED_CODE_0_1: () = ();
