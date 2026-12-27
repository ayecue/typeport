use duplex_core::{ErrorCode, Message, MessageSegment, Role};
use duplex_test_support::fixtures::{
    calculator_provider as v1, calculator_v2_provider as v2, login_provider,
};
use typecast_binary::{Binary, BinaryWriter};
use typecast_core::{Codec, Decode, Encode};

use crate::Migration;

pub struct AddConversion;

impl AddConversion {
    fn add_type_id() -> u32 {
        <v1::Add as Message>::ID
    }

    fn encode_value<T: Encode<Binary>>(
        value: &T,
        writer: &mut BinaryWriter,
    ) -> Result<(), ErrorCode> {
        Encode::<Binary>::encode(value, writer).map_err(|_| ErrorCode::MalformedMessage)
    }
}

impl Migration<Binary> for AddConversion {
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
        match (receiver, segment, type_id) {
            (Role::Provider, MessageSegment::Message, id) if id == Self::add_type_id() => {
                let message = <v1::Add as Decode<Binary>>::decode(reader)
                    .map_err(|_| ErrorCode::MalformedMessage)?;
                let v2_add = v2::Add {
                    terms: vec![message.a, message.b].into(),
                };

                Self::encode_value(&v2_add, writer)?;

                Ok(id)
            }
            (Role::Provider, MessageSegment::ResponseEnd, id) if id == Self::add_type_id() => {
                let value = <i64 as Decode<Binary>>::decode(reader)
                    .map_err(|_| ErrorCode::MalformedMessage)?;

                Self::encode_value(&value, writer)?;

                Ok(id)
            }
            _ => Err(ErrorCode::UnsupportedVersion),
        }
    }

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32> {
        match (receiver, type_id) {
            (Role::Provider | Role::Client, 0..=1) => Some(type_id),
            (Role::Provider, id) if id <= 5 => Some(type_id),
            _ => None,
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
        Migration::<Binary>::migrate(&AddConversion, segment, receiver, type_id, reader, writer)
    }

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32> {
        Migration::<Binary>::find_older_message(&AddConversion, receiver, type_id)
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
        Migration::<Binary>::migrate(&AddConversion, segment, receiver, type_id, reader, writer)
    }

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32> {
        Migration::<Binary>::find_older_message(&AddConversion, receiver, type_id)
    }
}

pub struct CrossProtocolStep;

impl Migration<Binary> for CrossProtocolStep {
    type Newer = login_provider::Service;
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
