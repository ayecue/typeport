use duplex_core::{Message, NoResponse};
use duplex_test_support::MemoryQueue;
use duplex_test_support::fixtures::calculator_client::{Log, User};
use typecast_binary::{Binary, BinaryReader, BinaryWriter, Error};
use typecast_core::{Decode, Encode};
use typedef_core::{Validatable, Validation, ValidationError};

pub struct ValidationLog {
    pub queue: MemoryQueue,
    pub log: Log<'static>,
}

impl Message for ValidationLog {
    type Exchange = NoResponse;
    type Sender = User;

    const ID: u32 = Log::ID;
    const SINCE: u16 = Log::SINCE;
}

impl Validatable for ValidationLog {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        self.queue.deliver();

        self.log.validate(validation)
    }
}

impl Encode<Binary> for ValidationLog {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        Encode::<Binary>::encode(&self.log, writer)
    }
}

impl Decode<Binary> for ValidationLog {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        Ok(Self {
            queue: MemoryQueue::default(),
            log: Decode::<Binary>::decode(reader)?,
        })
    }
}
