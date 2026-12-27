use duplex_core::{Message, NoResponse, NotificationMessage, SnapshotMessage};
use duplex_test_support::MemoryQueue;
use duplex_test_support::fixtures::tracking_provider::{Status, Tracker};
use typecast_binary::{Binary, BinaryWriter, Error};
use typecast_core::Encode;
use typedef_core::{Validatable, Validation, ValidationError};

pub struct ValidationStatus(pub MemoryQueue);

impl Message for ValidationStatus {
    type Exchange = NoResponse;
    type Sender = Tracker;

    const ID: u32 = Status::ID;
    const SINCE: u16 = Status::SINCE;
}

impl NotificationMessage for ValidationStatus {
    type Ref<'a> = <Status<'static> as NotificationMessage>::Ref<'a>;
}

impl SnapshotMessage for ValidationStatus {
    fn snapshot_key(&self) -> u32 {
        unreachable!()
    }
}

impl Validatable for ValidationStatus {
    fn validate(&self, _: &Validation) -> Result<(), ValidationError> {
        self.0.deliver();

        Ok(())
    }
}

impl Encode<Binary> for ValidationStatus {
    fn encode(&self, _: &mut BinaryWriter) -> Result<(), Error> {
        panic!("a retired generation cannot encode a submitted value")
    }
}
