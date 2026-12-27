use typecast_binary::{Binary, BinaryReader, BinaryWriter, Error};
use typecast_core::{Decode, Encode};

pub struct BinaryCodec;

impl BinaryCodec {
    pub fn encode_bytes<T: Encode<Binary> + ?Sized>(value: &T) -> Vec<u8> {
        Self::encode(value, BinaryWriter::new())
    }

    pub fn encode_bytes_at_minor<T: Encode<Binary> + ?Sized>(value: &T, minor: u16) -> Vec<u8> {
        let mut writer = BinaryWriter::new();

        writer.set_minor(minor);

        Self::encode(value, writer)
    }

    fn encode<T: Encode<Binary> + ?Sized>(value: &T, mut writer: BinaryWriter) -> Vec<u8> {
        value.encode(&mut writer).expect("the test value encodes");

        writer.into_bytes()
    }

    pub fn convert_peer_value<T: Decode<Binary>>(value: &(impl Encode<Binary> + ?Sized)) -> T {
        Self::decode(&Self::encode_bytes(value)).expect("both modules lay the type out alike")
    }

    pub fn decode<T: Decode<Binary>>(bytes: &[u8]) -> Result<T, Error> {
        let mut reader = BinaryReader::new(bytes);
        let value = T::decode(&mut reader)?;

        reader.verify_end()?;

        Ok(value)
    }
}
