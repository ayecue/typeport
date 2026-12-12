use std::borrow::Cow;
use std::collections::BTreeMap;

use typecast_core::{Decode, Encode};

use crate::error::Error;
use crate::{Binary, BinaryReader, BinaryWriter};

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;

impl<T: Encode<Binary>> Encode<Binary> for Option<T> {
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
}

impl<T: Decode<Binary>> Decode<Binary> for Option<T> {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        if reader.read_bool()? {
            T::decode(reader).map(Some)
        } else {
            Ok(None)
        }
    }
}

impl<T: Encode<Binary>> Encode<Binary> for [T] {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_length(self.len())?;

        self.iter().try_for_each(|item| item.encode(writer))
    }
}

impl<T: Encode<Binary>> Encode<Binary> for Vec<T> {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        self.as_slice().encode(writer)
    }
}

impl<T: Decode<Binary>> Decode<Binary> for Vec<T> {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        let (length, capacity) = reader.read_length_and_capacity()?;
        let mut items = Vec::with_capacity(capacity);

        for _ in 0..length {
            items.push(T::decode(reader)?);
        }

        Ok(items)
    }
}

impl<K: Encode<Binary>, V: Encode<Binary>> Encode<Binary> for BTreeMap<K, V> {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_length(self.len())?;

        self.iter().try_for_each(|(key, value)| {
            key.encode(writer)?;

            value.encode(writer)
        })
    }
}

impl<K: Decode<Binary> + Ord, V: Decode<Binary>> Decode<Binary> for BTreeMap<K, V> {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        let (length, _) = reader.read_length_and_capacity()?;
        let mut entries = BTreeMap::new();

        for _ in 0..length {
            let key = K::decode(reader)?;

            entries.insert(key, V::decode(reader)?);
        }

        Ok(entries)
    }
}

impl<B: Encode<Binary> + ToOwned + ?Sized> Encode<Binary> for Cow<'_, B> {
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
