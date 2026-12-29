use typecast_binary::{BinaryReader, BinaryWriter, Error};
use typedef_core::{Fixed32, Validation};

use crate::codec::{
    AckCodec, AckRef, BatchHeaderCodec, CloseCodec, OpenCodec, RefuseCodec, RouteCodec,
    ViolationCodec,
};
use crate::definition::{
    Ack, BatchHeader, Close, ErrorCode, Open, Refuse, Requirement, Role, Route, Version, Violation,
};

pub struct WireFixture;

impl WireFixture {
    pub fn encode_with<T>(
        value: &T,
        encode: fn(&T, &mut BinaryWriter) -> Result<(), Error>,
    ) -> Vec<u8> {
        let mut writer = BinaryWriter::new();

        encode(value, &mut writer).expect("the wire value encodes");

        writer.into_bytes()
    }

    pub fn decode_with<T>(
        bytes: &[u8],
        decode: fn(&mut BinaryReader<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut reader = BinaryReader::new(bytes);
        let value = decode(&mut reader)?;

        reader.verify_end()?;

        Ok(value)
    }

    pub fn decode_validated_with<T>(
        bytes: &[u8],
        decode: fn(&mut BinaryReader<'_>, &Validation) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut reader = BinaryReader::new(bytes).with_validation(true);
        let value = decode(&mut reader, &Validation::Any)?;

        reader.verify_end()?;

        Ok(value)
    }

    pub fn create_open_batch_header() -> BatchHeader {
        BatchHeader { core: 1, slices: 1 }
    }

    pub fn create_open_batch_route() -> Route {
        Route {
            from: Role::Client,
            channel: Fixed32(0xc97f_2f32),
            connection: Fixed32(0),
        }
    }

    pub fn create_open_control() -> Open {
        Open {
            id: Fixed32(0),
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 1, minor: 0 },
            fingerprint: Fixed32(0x31ff_8649),
        }
    }

    pub fn create_ack(deprecation: Option<&str>) -> Ack {
        Ack {
            id: Fixed32(7),
            connection: Fixed32(42),
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 2, minor: 3 },
            fingerprint: Fixed32(0x1234_5678),
            deprecation: deprecation.map(str::to_owned),
        }
    }

    pub fn create_refuse(reason: u32) -> Refuse {
        Refuse {
            id: Fixed32(9),
            reason,
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 2, minor: 1 },
            majors: vec![1, 2],
        }
    }

    pub fn create_close() -> Close {
        Close {
            reason: ErrorCode::ClosedChannel,
        }
    }

    pub fn create_violation(path: Vec<u32>, requirement: Requirement) -> Violation {
        Violation { path, requirement }
    }

    pub fn encode_batch_header(header: BatchHeader) -> Vec<u8> {
        Self::encode_with(&header, BatchHeaderCodec::encode)
    }

    pub fn encode_route(route: &Route) -> Vec<u8> {
        Self::encode_with(route, RouteCodec::encode)
    }

    pub fn encode_open(open: &Open) -> Vec<u8> {
        Self::encode_with(open, OpenCodec::encode)
    }

    pub fn encode_ack(ack: &Ack) -> Vec<u8> {
        Self::encode_with(ack, AckCodec::encode)
    }

    pub fn encode_refuse(refuse: &Refuse) -> Vec<u8> {
        Self::encode_with(refuse, RefuseCodec::encode)
    }

    pub fn encode_close(close: Close) -> Vec<u8> {
        Self::encode_with(&close, CloseCodec::encode)
    }

    pub fn encode_violation(violation: &Violation) -> Vec<u8> {
        Self::encode_with(violation, ViolationCodec::encode)
    }

    pub fn decode_ack_ref(bytes: &[u8]) -> Result<AckRef<'_>, Error> {
        let mut reader = BinaryReader::new(bytes);
        let value = AckCodec::decode_ref(&mut reader)?;

        reader.verify_end()?;

        Ok(value)
    }

    pub fn decode_ack_ref_validated(bytes: &[u8]) -> Result<AckRef<'_>, Error> {
        let mut reader = BinaryReader::new(bytes).with_validation(true);
        let value = AckCodec::decode_ref_with_validation(&mut reader, &Validation::Any)?;

        reader.verify_end()?;

        Ok(value)
    }
}
