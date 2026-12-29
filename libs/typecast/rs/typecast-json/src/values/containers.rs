use std::borrow::Cow;
use std::collections::BTreeMap;

use typecast_core::{Decode, Encode};
use typedef_core::RecordKey;

use crate::{EncodeFailure, Error, Json, JsonKey, JsonReader, JsonWriter};

impl<T: Encode<Json>> Encode<Json> for Option<T> {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        match self {
            Some(value) => value.encode(writer),
            None => {
                writer.write_null();

                Ok(())
            }
        }
    }
}

impl<T: Decode<Json>> Decode<Json> for Option<T> {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        if reader.is_null()? {
            reader.read_null()?;

            Ok(None)
        } else {
            T::decode(reader).map(Some)
        }
    }
}

impl<T: Encode<Json>> Encode<Json> for [T] {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.begin_array();

        for item in self {
            item.encode(writer)?;
        }

        writer.end_array();

        Ok(())
    }
}

impl<T: Encode<Json>> Encode<Json> for Vec<T> {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        self.as_slice().encode(writer)
    }
}

impl<T: Decode<Json>> Decode<Json> for Vec<T> {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        let mut items = Vec::new();

        reader.read_array(|reader| {
            items.push(T::decode(reader)?);

            Ok(())
        })?;

        Ok(items)
    }
}

impl<K: RecordKey, V: Encode<Json>> Encode<Json> for BTreeMap<K, V> {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.begin_object();

        for (key, value) in self {
            if writer.minor() < key.key_minor() {
                return Err(Error::Encode(EncodeFailure::Unavailable));
            }

            writer.write_key(key.as_key());
            value.encode(writer)?;
        }

        writer.end_object();

        Ok(())
    }
}

impl<K: JsonKey + Ord, V: Decode<Json>> Decode<Json> for BTreeMap<K, V> {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        let mut entries = Self::new();

        reader.read_object(|reader, text| {
            let Some(key) = reader.read_record_key(text)? else {
                return Ok(true);
            };
            let value = V::decode(reader)?;

            entries.insert(key, value);

            Ok(true)
        })?;

        Ok(entries)
    }
}

impl<B: Encode<Json> + ToOwned + ?Sized> Encode<Json> for Cow<'_, B> {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        (**self).encode(writer)
    }
}

impl<B: ToOwned + ?Sized> Decode<Json> for Cow<'_, B>
where
    B::Owned: Decode<Json>,
{
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        B::Owned::decode(reader).map(Cow::Owned)
    }
}
