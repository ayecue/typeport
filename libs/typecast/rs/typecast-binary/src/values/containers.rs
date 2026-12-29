use std::borrow::Cow;
use std::collections::BTreeMap;

use typecast_core::{Append, Decode, Encode};

use crate::error::Error;
use crate::{Binary, BinaryReader, BinaryWriter};

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;

impl<T: Encode<Binary>> Encode<Binary> for Option<T> {
    fn encode_append(&self, mut output: Append<'_>) -> Result<(), Error> {
        if let Some(value) = self {
            output.write_byte(PRESENT);

            value.encode_append(output)
        } else {
            output.write_byte(ABSENT);

            Ok(())
        }
    }

    fn encode_append_items(items: &[Self], mut output: Append<'_>) -> Result<(), Error> {
        if T::encode_append_option_items(items, output.reborrow(output.minor(), output.layout()))? {
            return Ok(());
        }

        BinaryWriter::start_append(output.reborrow(output.minor(), output.layout()))
            .write_presence_bits(items.len(), |index| items[index].is_some());

        for value in items.iter().flatten() {
            value.encode_append(output.reborrow(output.minor(), output.layout()))?;
        }

        Ok(())
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        match self {
            None => {
                writer.write_byte(ABSENT);

                Ok(())
            }
            Some(value) => {
                writer.write_byte(PRESENT);

                value.encode(writer)
            }
        }
    }

    fn encode_items(items: &[Self], writer: &mut BinaryWriter) -> Result<(), Error> {
        if T::encode_option_items(items, writer)? {
            return Ok(());
        }

        writer.write_presence_bits(items.len(), |index| items[index].is_some());

        for value in items.iter().flatten() {
            value.encode(writer)?;
        }

        Ok(())
    }
}

impl<T: Decode<Binary>> Decode<Binary> for Option<T> {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        if reader.read_bool()? {
            T::decode(reader).map(Some)
        } else {
            Ok(None)
        }
    }

    fn decode_items(
        reader: &mut BinaryReader<'_>,
        length: usize,
        capacity: usize,
    ) -> Result<Vec<Self>, Error> {
        if let Some(items) = T::decode_option_items(reader, length, capacity)? {
            return Ok(items);
        }

        let bits = reader.read_presence_bits(length)?;
        let mut items = Vec::with_capacity(length);

        for index in 0..length {
            if (bits[index >> 3] & (1 << (index & 7))) != 0 {
                items.push(Some(T::decode(reader)?));
            } else {
                items.push(None);
            }
        }

        Ok(items)
    }
}

impl<T: Encode<Binary>> Encode<Binary> for [T] {
    fn encode_append(&self, mut output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output.reborrow(output.minor(), output.layout()))
            .write_length(self.len())?;

        T::encode_append_items(self, output)
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_length(self.len())?;

        T::encode_items(self, writer)
    }
}

impl<T: Encode<Binary>> Encode<Binary> for Vec<T> {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        self.as_slice().encode_append(output)
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        self.as_slice().encode(writer)
    }
}

impl<T: Decode<Binary>> Decode<Binary> for Vec<T> {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        let (length, capacity) = reader.read_length_and_capacity()?;

        T::decode_items(reader, length, capacity)
    }
}

impl<K: Encode<Binary>, V: Encode<Binary>> Encode<Binary> for BTreeMap<K, V> {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        let (key_layout, value_layout) = output.layout().record_layouts();
        let mut writer = BinaryWriter::start_append(output);

        writer.write_length(self.len())?;

        self.iter().try_for_each(|(key, value)| {
            writer.with_string_layout(key_layout, |writer| writer.write_value(key))?;

            writer.with_string_layout(value_layout, |writer| writer.write_value(value))
        })
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_length(self.len())?;

        let (key_layout, value_layout) = writer.string_layout.record_layouts();

        self.iter().try_for_each(|(key, value)| {
            writer.with_string_layout(key_layout, |writer| key.encode(writer))?;

            writer.with_string_layout(value_layout, |writer| value.encode(writer))
        })
    }
}

impl<K: Decode<Binary> + Ord, V: Decode<Binary>> Decode<Binary> for BTreeMap<K, V> {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        let (length, _) = reader.read_length_and_capacity()?;
        let (key_layout, value_layout) = reader.string_layout.record_layouts();
        let mut entries = BTreeMap::new();

        for _ in 0..length {
            let key = reader.with_string_layout(key_layout, K::decode)?;

            entries.insert(key, reader.with_string_layout(value_layout, V::decode)?);
        }

        Ok(entries)
    }
}

impl<B: Encode<Binary> + ToOwned + ?Sized> Encode<Binary> for Cow<'_, B> {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        self.as_ref().encode_append(output)
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        self.as_ref().encode(writer)
    }
}

impl<B: ToOwned + ?Sized> Decode<Binary> for Cow<'_, B>
where
    B::Owned: Decode<Binary>,
{
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        B::Owned::decode(reader).map(Cow::Owned)
    }
}
