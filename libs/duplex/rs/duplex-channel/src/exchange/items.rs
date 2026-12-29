use duplex_transport::Error;

use crate::codec::Payload;

pub(crate) trait ItemSource {
    fn write_next(
        &mut self,
        write: &mut dyn FnMut(&dyn Payload) -> Result<(), Error>,
    ) -> Option<Result<(), Error>>;

    fn peek_write(
        &mut self,
        write: &mut dyn FnMut(&dyn Payload) -> Result<(), Error>,
    ) -> Option<Result<(), Error>>;

    fn advance(&mut self);
}
