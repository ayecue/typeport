use std::borrow::Cow;
use std::collections::BTreeMap;

use typecast_core::{Decode, ValidatedDecode};
use typedef_core::{Bytes, Fixed32, Fixed64, Validatable, Validation};

use crate::error::Error;
use crate::{Binary, BinaryReader};

macro_rules! impl_decode_with_validation {
    ($($ty:ty),*) => {
        $(
            impl ValidatedDecode<Binary> for $ty {
                fn decode_with_validation(reader: &mut BinaryReader<'_>, validation: &Validation) -> Result<Self, Error> {
                    let value = Self::decode(reader)?;
                    if reader.validates() {
                        value.validate(validation)?;
                    }
                    Ok(value)
                }
            }
        )*
    };
}

impl_decode_with_validation!(
    u8, u16, u32, u64, i8, i16, i32, i64, Fixed32, Fixed64, f32, f64
);

macro_rules! impl_decode_without_validation {
    ($($ty:ty),*) => {
        $(
            impl ValidatedDecode<Binary> for $ty {
                fn decode_with_validation(reader: &mut BinaryReader<'_>, _: &Validation) -> Result<Self, Error> {
                    Self::decode(reader)
                }
            }
        )*
    };
}

impl ValidatedDecode<Binary> for bool {
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        _: &Validation,
    ) -> Result<Self, Error> {
        Self::decode(reader)
    }

    fn decode_items_with_validation(
        reader: &mut BinaryReader<'_>,
        length: usize,
        _: usize,
        _: &Validation,
    ) -> Result<Option<Vec<Self>>, Error> {
        reader.read_bool_bits(length).map(Some)
    }
}

impl_decode_without_validation!(char, (), std::convert::Infallible);

impl ValidatedDecode<Binary> for String {
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        if !reader.validates() {
            return Self::decode(reader);
        }

        if matches!(reader.string_layout, typecast_core::StringLayout::Utf16Le) {
            let value = reader.read_utf16_le()?;

            value.validate(validation)?;

            return Ok(value);
        }

        let length = reader.read_length()?;

        validation.verify_length(length)?;

        let bytes = reader.take(length)?;

        validation.verify_pattern(bytes)?;

        BinaryReader::decode_utf8(bytes).map(str::to_owned)
    }
}

impl ValidatedDecode<Binary> for Bytes {
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        if !reader.validates() {
            return Self::decode(reader);
        }

        let length = reader.read_length()?;

        validation.verify_length(length)?;

        Ok(Self(reader.take(length)?.to_vec()))
    }
}

impl<T: ValidatedDecode<Binary>> ValidatedDecode<Binary> for Option<T> {
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        if reader.read_bool()? {
            T::decode_with_validation(reader, validation).map(Some)
        } else {
            Ok(None)
        }
    }

    fn decode_items_with_validation(
        reader: &mut BinaryReader<'_>,
        length: usize,
        capacity: usize,
        validation: &Validation,
    ) -> Result<Option<Vec<Self>>, Error> {
        if let Some(items) = T::decode_option_items(reader, length, capacity)? {
            return Ok(Some(items));
        }

        let bits = reader.read_presence_bits(length)?;
        let mut items = Vec::with_capacity(length);

        for index in 0..length {
            if (bits[index >> 3] & (1 << (index & 7))) != 0 {
                items.push(Some(
                    T::decode_with_validation(reader, validation)
                        .map_err(|error| error.prepend_field_position(index))?,
                ));
            } else {
                items.push(None);
            }
        }

        Ok(Some(items))
    }
}

impl<T: ValidatedDecode<Binary>> ValidatedDecode<Binary> for Vec<T> {
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        if !reader.validates() {
            return Self::decode(reader);
        }

        let (length, capacity) = reader.read_length_and_capacity()?;

        validation.verify_length(length)?;

        let item = validation.item();

        if let Some(items) = T::decode_items_with_validation(reader, length, capacity, item)? {
            return Ok(items);
        }

        let mut items = Vec::with_capacity(capacity);

        for index in 0..length {
            items.push(
                T::decode_with_validation(reader, item)
                    .map_err(|error| error.prepend_field_position(index))?,
            );
        }

        Ok(items)
    }
}

impl<K: ValidatedDecode<Binary> + Ord, V: ValidatedDecode<Binary>> ValidatedDecode<Binary>
    for BTreeMap<K, V>
{
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        if !reader.validates() {
            return Self::decode(reader);
        }

        let (length, _) = reader.read_length_and_capacity()?;

        validation.verify_length(length)?;

        let (key_validation, value_validation) = (validation.key(), validation.value());
        let (key_layout, value_layout) = reader.string_layout.record_layouts();
        let mut entries = BTreeMap::new();

        for index in 0..length {
            let key = reader
                .with_string_layout(key_layout, |reader| {
                    K::decode_with_validation(reader, key_validation)
                })
                .map_err(|error| error.prepend_field_position(index))?;
            let value = reader
                .with_string_layout(value_layout, |reader| {
                    V::decode_with_validation(reader, value_validation)
                })
                .map_err(|error| error.prepend_field_position(index))?;

            entries.insert(key, value);
        }

        Ok(entries)
    }
}

impl<B: ToOwned + ?Sized> ValidatedDecode<Binary> for Cow<'_, B>
where
    B::Owned: ValidatedDecode<Binary>,
{
    fn decode_with_validation(
        reader: &mut BinaryReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        B::Owned::decode_with_validation(reader, validation).map(Cow::Owned)
    }
}
