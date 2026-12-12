use typecast_core::{Decode, Encode};
use typedef_core::{Bytes, Fixed32, Fixed64};

use crate::error::Error;
use crate::{Binary, BinaryReader, BinaryWriter};

impl Encode<Binary> for Fixed32 {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_fixed32(self.0);

        Ok(())
    }
}

impl Decode<Binary> for Fixed32 {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        reader.read_fixed32().map(Self)
    }
}

impl Encode<Binary> for Fixed64 {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_fixed64(self.0);

        Ok(())
    }
}

impl Decode<Binary> for Fixed64 {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        reader.read_fixed64().map(Self)
    }
}

impl Encode<Binary> for Bytes {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_bytes(&self.0)
    }
}

impl Decode<Binary> for Bytes {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        reader.read_bytes().map(Self::from)
    }
}
