use duplex_transport::Error;
use typecast_binary::BinaryWriter;
use typedef_core::{Validation, ValidationError};

use super::Payload;

pub(crate) struct RawPayload<'a>(pub(crate) &'a [u8]);

impl Payload for RawPayload<'_> {
    fn validate(&self, _: &Validation) -> Result<(), ValidationError> {
        Ok(())
    }

    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error> {
        frames.write_raw(self.0);

        Ok(())
    }

    fn encode_to_bytes(&self) -> Result<Vec<u8>, Error> {
        Ok(self.0.to_vec())
    }
}
