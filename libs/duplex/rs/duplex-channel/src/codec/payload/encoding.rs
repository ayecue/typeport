use duplex_transport::Error;
use typecast_binary::BinaryWriter;
use typedef_core::{Validation, ValidationError};

pub(crate) trait Payload {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError>;

    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error>;

    /// Encodes at the newest minor.
    fn encode_to_bytes(&self) -> Result<Vec<u8>, Error>;
}
