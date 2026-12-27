use duplex_core::{ErrorCode, Message, MessageSegment, Role};
use duplex_provider::Migration;
use duplex_test_support::fixtures::{calculator_provider as v1, calculator_v2_provider as v2};
use typecast_binary::Binary;
use typecast_core::{Codec, Decode, Encode};

struct AddPassThrough;

impl AddPassThrough {
    fn apply(
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        reader: &mut <Binary as Codec>::Reader<'_>,
        writer: &mut <Binary as Codec>::Writer,
    ) -> Result<u32, ErrorCode> {
        if receiver == Role::Provider
            && segment == MessageSegment::Message
            && type_id == <v1::Add as Message>::ID
        {
            let message = <v1::Add as Decode<Binary>>::decode(reader)
                .map_err(|_| ErrorCode::MalformedMessage)?;
            let v2_add = v2::Add {
                terms: vec![message.a, message.b].into(),
            };

            Encode::<Binary>::encode(&v2_add, writer).map_err(|_| ErrorCode::MalformedMessage)?;

            Ok(type_id)
        } else {
            Err(ErrorCode::UnsupportedVersion)
        }
    }
}

pub struct StepA;

impl Migration<Binary> for StepA {
    type Newer = v2::Calculator;
    type Older = v1::Calculator;

    fn migrate(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        reader: &mut <Binary as Codec>::Reader<'_>,
        writer: &mut <Binary as Codec>::Writer,
    ) -> Result<u32, ErrorCode> {
        AddPassThrough::apply(segment, receiver, type_id, reader, writer)
    }

    fn find_older_message(&self, _receiver: Role, type_id: u32) -> Option<u32> {
        (type_id <= 5).then_some(type_id)
    }
}

pub struct StepB;

impl Migration<Binary> for StepB {
    type Newer = v2::Calculator;
    type Older = v1::Calculator;

    fn migrate(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        reader: &mut <Binary as Codec>::Reader<'_>,
        writer: &mut <Binary as Codec>::Writer,
    ) -> Result<u32, ErrorCode> {
        AddPassThrough::apply(segment, receiver, type_id, reader, writer)
    }

    fn find_older_message(&self, _receiver: Role, type_id: u32) -> Option<u32> {
        (type_id <= 5).then_some(type_id)
    }
}

pub struct CrossProtocolStep;

impl Migration<Binary> for CrossProtocolStep {
    type Newer = duplex_test_support::fixtures::login_provider::Service;
    type Older = v1::Calculator;

    fn migrate(
        &self,
        _segment: MessageSegment,
        _receiver: Role,
        type_id: u32,
        _reader: &mut <Binary as Codec>::Reader<'_>,
        _writer: &mut <Binary as Codec>::Writer,
    ) -> Result<u32, ErrorCode> {
        Ok(type_id)
    }

    fn find_older_message(&self, _receiver: Role, type_id: u32) -> Option<u32> {
        Some(type_id)
    }
}
