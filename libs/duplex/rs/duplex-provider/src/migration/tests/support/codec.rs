use duplex_core::Peer;
use duplex_test_support::fixtures::{calculator_provider as v1, calculator_v2_provider as v2};
use typecast_binary::{Binary, BinaryWriter};
use typecast_core::Encode;

pub type V1Protocol = <v1::Calculator as Peer>::Protocol;
pub type V2Protocol = <v2::Calculator as Peer>::Protocol;

pub struct BodyCodec;

impl BodyCodec {
    pub fn encode_add(add: &v1::Add) -> Vec<u8> {
        let mut writer = BinaryWriter::new();

        Encode::<Binary>::encode(add, &mut writer).expect("v1 Add encodes");

        writer.into_bytes()
    }
}
