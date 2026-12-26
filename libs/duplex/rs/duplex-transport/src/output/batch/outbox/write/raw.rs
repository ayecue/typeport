use duplex_strategy::Bundle;
use typecast_binary::BinaryWriter;

use crate::error::Error;
use crate::frame::{FrameEncoder, Route};
use crate::output::batch::BatchStorage;

pub struct RawBatchWriter<'a> {
    storage: &'a mut BatchStorage,
}

impl RawBatchWriter<'_> {
    pub(in crate::output) fn new(storage: &mut BatchStorage) -> RawBatchWriter<'_> {
        RawBatchWriter { storage }
    }

    pub fn write_slice(
        &mut self,
        route: Route,
        bundle: Bundle,
        write: impl FnOnce(&mut FrameEncoder<'_>) -> Result<(), Error>,
    ) -> Result<bool, Error> {
        self.storage
            .encode(route, bundle, BinaryWriter::NEWEST_MINOR, usize::MAX, write)
    }
}
