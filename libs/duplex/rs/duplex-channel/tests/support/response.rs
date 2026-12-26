use std::rc::Rc;

use duplex_channel::ValueResponse;
use duplex_core::Message;
use duplex_test_support::fixtures::calculator_provider::Add;
use typecast_binary::{Binary, BinaryReader, BinaryWriter, Error};
use typecast_core::{Decode, Encode, ValidatedDecode};
use typedef_core::{Validatable, Validation, ValidationError};

pub struct TrackedAdd;

pub struct TrackedSum(pub Rc<i64>);

impl Message for TrackedAdd {
    type Exchange = ValueResponse<TrackedSum>;
    type Sender = <Add as Message>::Sender;

    const ID: u32 = Add::ID;
    const SINCE: u16 = Add::SINCE;
}

impl Validatable for TrackedAdd {
    fn validate(&self, _: &Validation) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl Decode<Binary> for TrackedAdd {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        <Add as Decode<Binary>>::decode(reader).map(|_| Self)
    }
}

impl ValidatedDecode<Binary> for TrackedAdd {
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        <Add as ValidatedDecode<Binary>>::decode_with_validation(reader, validation).map(|_| Self)
    }
}

impl Validatable for TrackedSum {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        self.0.validate(validation)
    }
}

impl Encode<Binary> for TrackedSum {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        Encode::<Binary>::encode(self.0.as_ref(), writer)
    }
}

impl Decode<Binary> for TrackedSum {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        <i64 as Decode<Binary>>::decode(reader).map(|value| Self(Rc::new(value)))
    }
}

impl ValidatedDecode<Binary> for TrackedSum {
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        <i64 as ValidatedDecode<Binary>>::decode_with_validation(reader, validation)
            .map(|value| Self(Rc::new(value)))
    }
}
