use std::borrow::Cow;
use std::collections::BTreeMap;
use std::convert::Infallible;

use typecast_core::{Decode, ValidatedDecode};
use typedef_core::{Bytes, Fixed32, Fixed64, Validatable, Validation};

use crate::{Error, Json, JsonKey, JsonReader};

macro_rules! impl_decode_with_validation {
    ($($ty:ty),*) => {
        $(
            impl ValidatedDecode<Json> for $ty {
                fn decode_with_validation(reader: &mut JsonReader<'_>, validation: &Validation) -> Result<Self, Error> {
                    if !reader.validates() {
                        return Self::decode(reader);
                    }

                    let start = reader.begin_value()?;
                    let value = Self::decode(reader)?;

                    value.validate(validation).map_err(|error| reader.fail_validation(start, error, validation))?;

                    Ok(value)
                }
            }
        )*
    };
}

impl_decode_with_validation!(
    u8, u16, u32, u64, i8, i16, i32, i64, Fixed32, Fixed64, f32, f64, String, Bytes
);

macro_rules! impl_decode_without_validation {
    ($($ty:ty),*) => {
        $(
            impl ValidatedDecode<Json> for $ty {
                fn decode_with_validation(reader: &mut JsonReader<'_>, _: &Validation) -> Result<Self, Error> {
                    Self::decode(reader)
                }
            }
        )*
    };
}

impl_decode_without_validation!(bool, char, (), Infallible);

impl<T: ValidatedDecode<Json>> ValidatedDecode<Json> for Option<T> {
    fn decode_with_validation(
        reader: &mut JsonReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        if reader.is_null()? {
            reader.read_null()?;

            Ok(None)
        } else {
            T::decode_with_validation(reader, validation).map(Some)
        }
    }
}

impl<T: ValidatedDecode<Json>> ValidatedDecode<Json> for Vec<T> {
    fn decode_with_validation(
        reader: &mut JsonReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        if !reader.validates() {
            return Self::decode(reader);
        }

        let start = reader.begin_value()?;
        let item = validation.item();
        let mut items = Vec::new();

        reader.read_array(|reader| {
            items.push(T::decode_with_validation(reader, item)?);

            Ok(())
        })?;
        validation
            .verify_length(items.len())
            .map_err(|error| reader.fail_validation(start, error, validation))?;

        Ok(items)
    }
}

impl<K: JsonKey + Ord + Validatable, V: ValidatedDecode<Json>> ValidatedDecode<Json>
    for BTreeMap<K, V>
{
    fn decode_with_validation(
        reader: &mut JsonReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        if !reader.validates() {
            return Self::decode(reader);
        }

        let start = reader.begin_value()?;
        let (key_validation, value_validation) = (validation.key(), validation.value());
        let mut entries = Self::new();

        reader.read_object(|reader, text| {
            let Some(key): Option<K> = reader.read_record_key(text)? else {
                return Ok(true);
            };

            key.validate(key_validation).map_err(|error| {
                reader.fail_validation(reader.key_offset(), error, key_validation)
            })?;

            let value = V::decode_with_validation(reader, value_validation)?;

            entries.insert(key, value);

            Ok(true)
        })?;
        validation
            .verify_length(entries.len())
            .map_err(|error| reader.fail_validation(start, error, validation))?;

        Ok(entries)
    }
}

impl<B: ToOwned + ?Sized> ValidatedDecode<Json> for Cow<'_, B>
where
    B::Owned: ValidatedDecode<Json>,
{
    fn decode_with_validation(
        reader: &mut JsonReader<'_>,
        validation: &Validation,
    ) -> Result<Self, Error> {
        B::Owned::decode_with_validation(reader, validation).map(Cow::Owned)
    }
}
