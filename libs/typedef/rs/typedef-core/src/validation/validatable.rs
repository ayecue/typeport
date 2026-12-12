use std::borrow::Cow;
use std::collections::BTreeMap;

use super::{Validation, ValidationError};
use crate::values::{Bytes, Fixed32, Fixed64};

#[doc(hidden)]
pub trait Validatable {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError>;
}

macro_rules! integers {
    ($($ty:ty),*) => {
        $(
            impl Validatable for $ty {
                fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
                    validation.verify_integer(i128::from(*self))
                }
            }
        )*
    };
}

integers!(u8, u16, u32, u64, i8, i16, i32, i64);

macro_rules! fixed {
    ($($ty:ty),*) => {
        $(
            impl Validatable for $ty {
                fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
                    validation.verify_integer(i128::from(self.0))
                }
            }
        )*
    };
}

fixed!(Fixed32, Fixed64);

macro_rules! floats {
    ($($ty:ty),*) => {
        $(
            impl Validatable for $ty {
                fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
                    validation.verify_float(f64::from(*self))
                }
            }
        )*
    };
}

floats!(f32, f64);

macro_rules! impl_always_valid {
    ($($ty:ty),*) => {
        $(
            impl Validatable for $ty {
                fn validate(&self, _: &Validation) -> Result<(), ValidationError> {
                    Ok(())
                }
            }
        )*
    };
}

impl_always_valid!(bool, char, (), std::convert::Infallible);

impl Validatable for str {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        validation.verify_text(self)
    }
}

impl Validatable for String {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        validation.verify_text(self)
    }
}

impl Validatable for Bytes {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        validation.verify_length(self.0.len())
    }
}

impl<T: Validatable> Validatable for Option<T> {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        self.as_ref()
            .map_or(Ok(()), |value| value.validate(validation))
    }
}

impl<T: Validatable> Validatable for [T] {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        validation.verify_length(self.len())?;

        let item = validation.item();

        self.iter().enumerate().try_for_each(|(index, value)| {
            value
                .validate(item)
                .map_err(|error| error.prepend_position(index))
        })
    }
}

impl<T: Validatable> Validatable for Vec<T> {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        self.as_slice().validate(validation)
    }
}

impl<K: Validatable, V: Validatable> Validatable for BTreeMap<K, V> {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        validation.verify_length(self.len())?;

        let (key_validation, value_validation) = (validation.key(), validation.value());

        self.iter()
            .enumerate()
            .try_for_each(|(index, (key, value))| {
                key.validate(key_validation)
                    .and_then(|()| value.validate(value_validation))
                    .map_err(|error| error.prepend_position(index))
            })
    }
}

impl<B: Validatable + ToOwned + ?Sized> Validatable for Cow<'_, B> {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        self.as_ref().validate(validation)
    }
}

impl<T: Validatable + ?Sized> Validatable for &T {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        (**self).validate(validation)
    }
}
