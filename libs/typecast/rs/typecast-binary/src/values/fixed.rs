use typecast_core::{Append, Decode, Encode};
use typedef_core::{Bytes, Fixed32, Fixed64};

use crate::error::Error;
use crate::{Binary, BinaryReader, BinaryWriter};

impl Encode<Binary> for Fixed32 {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output).write_fixed32(self.0);

        Ok(())
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_fixed32(self.0);

        Ok(())
    }

    fn encode_items(items: &[Self], writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.output().write_fixed32_slice(items);

        Ok(())
    }

    fn encode_append_items(items: &[Self], output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output).write_fixed32_slice(items);

        Ok(())
    }
}

impl Decode<Binary> for Fixed32 {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        reader.read_fixed32().map(Self)
    }

    fn decode_items(
        reader: &mut BinaryReader<'_>,
        length: usize,
        _: usize,
    ) -> Result<Vec<Self>, Error> {
        reader.read_fixed_items(length, |bytes| Self(u32::from_le_bytes(bytes)))
    }
}

impl Encode<Binary> for Fixed64 {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output).write_fixed64(self.0);

        Ok(())
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_fixed64(self.0);

        Ok(())
    }

    fn encode_items(items: &[Self], writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.output().write_fixed64_slice(items);

        Ok(())
    }

    fn encode_append_items(items: &[Self], output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output).write_fixed64_slice(items);

        Ok(())
    }
}

impl Decode<Binary> for Fixed64 {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        reader.read_fixed64().map(Self)
    }

    fn decode_items(
        reader: &mut BinaryReader<'_>,
        length: usize,
        _: usize,
    ) -> Result<Vec<Self>, Error> {
        reader.read_fixed_items(length, |bytes| Self(u64::from_le_bytes(bytes)))
    }
}

impl Encode<Binary> for Bytes {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output).write_bytes(&self.0)
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_bytes(&self.0)
    }
}

impl Decode<Binary> for Bytes {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        reader.read_bytes().map(Self::from)
    }
}
