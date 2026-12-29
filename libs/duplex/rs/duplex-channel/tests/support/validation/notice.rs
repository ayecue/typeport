use duplex_core::{Message, NoResponse};
use duplex_test_support::MemoryQueue;
use duplex_test_support::fixtures::tracking_provider::{Notice, Tracker};
use typecast_binary::{Binary, BinaryReader, BinaryWriter, Error};
use typecast_core::{Decode, Encode};
use typedef_core::{Validatable, Validation, ValidationError};

pub struct ValidationNotice(pub MemoryQueue);

impl Message for ValidationNotice {
    type Exchange = NoResponse;
    type Sender = Tracker;

    const ID: u32 = Notice::ID;
    const SINCE: u16 = Notice::SINCE;
}

impl Validatable for ValidationNotice {
    fn validate(&self, _: &Validation) -> Result<(), ValidationError> {
        self.0.deliver();

        Ok(())
    }
}

impl Encode<Binary> for ValidationNotice {
    fn encode(&self, _: &mut BinaryWriter) -> Result<(), Error> {
        panic!("a retired generation cannot encode a new frame")
    }
}

impl Decode<Binary> for ValidationNotice {
    fn decode(_: &mut BinaryReader<'_>) -> Result<Self, Error> {
        unreachable!()
    }
}
