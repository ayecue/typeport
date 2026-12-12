mod error;
mod pattern;
mod validatable;

pub use error::{Requirement, ValidationError};
pub use pattern::Pattern;
pub use validatable::Validatable;

#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub enum Validation {
    Any,
    Length {
        min: u32,
        max: u32,
        pattern: Option<&'static Pattern>,
    },
    Integer {
        min: i128,
        max: i128,
    },
    Float {
        min: f64,
        max: f64,
    },
    Items {
        min: u32,
        max: u32,
        item: &'static Validation,
    },
    Entries {
        min: u32,
        max: u32,
        key: &'static Validation,
        value: &'static Validation,
    },
}

impl Validation {
    #[must_use]
    pub fn describe(&self, requirement: Requirement) -> String {
        let bound = match (*self, requirement) {
            (
                Self::Length { min, .. } | Self::Items { min, .. } | Self::Entries { min, .. },
                Requirement::MinLength,
            ) => min.to_string(),
            (
                Self::Length { max, .. } | Self::Items { max, .. } | Self::Entries { max, .. },
                Requirement::MaxLength,
            ) => max.to_string(),
            (Self::Integer { min, .. }, Requirement::Minimum) => min.to_string(),
            (Self::Integer { max, .. }, Requirement::Maximum) => max.to_string(),
            (Self::Float { min, .. }, Requirement::Minimum) => min.to_string(),
            (Self::Float { max, .. }, Requirement::Maximum) => max.to_string(),
            _ => return requirement.to_string(),
        };

        requirement.describe_bound(bound)
    }

    pub fn verify_length(&self, length: usize) -> Result<(), ValidationError> {
        let (Self::Length { min, max, .. }
        | Self::Items { min, max, .. }
        | Self::Entries { min, max, .. }) = *self
        else {
            return Ok(());
        };

        if length < min as usize {
            return Err(ValidationError::new(Requirement::MinLength));
        }

        if length > max as usize {
            return Err(ValidationError::new(Requirement::MaxLength));
        }

        Ok(())
    }

    /// For a value whose length is still growing.
    pub fn verify_max_length(&self, length: usize) -> Result<(), ValidationError> {
        match *self {
            Self::Length { max, .. } | Self::Items { max, .. } | Self::Entries { max, .. }
                if length > max as usize =>
            {
                Err(ValidationError::new(Requirement::MaxLength))
            }
            _ => Ok(()),
        }
    }

    pub fn verify_pattern(&self, bytes: &[u8]) -> Result<(), ValidationError> {
        match self {
            Self::Length {
                pattern: Some(pattern),
                ..
            } if !pattern.matches(bytes) => Err(ValidationError::new(Requirement::Pattern)),
            _ => Ok(()),
        }
    }

    #[must_use]
    pub fn item(&self) -> &Self {
        match self {
            Self::Items { item, .. } => item,
            _ => &Self::Any,
        }
    }

    #[must_use]
    pub fn key(&self) -> &Self {
        match self {
            Self::Entries { key, .. } => key,
            _ => &Self::Any,
        }
    }

    #[must_use]
    pub fn value(&self) -> &Self {
        match self {
            Self::Entries { value, .. } => value,
            _ => &Self::Any,
        }
    }

    fn verify_text(&self, text: &str) -> Result<(), ValidationError> {
        self.verify_length(text.len())?;

        self.verify_pattern(text.as_bytes())
    }

    fn verify_integer(&self, value: i128) -> Result<(), ValidationError> {
        match *self {
            Self::Integer { min, .. } if value < min => {
                Err(ValidationError::new(Requirement::Minimum))
            }
            Self::Integer { max, .. } if value > max => {
                Err(ValidationError::new(Requirement::Maximum))
            }
            _ => Ok(()),
        }
    }

    fn verify_float(&self, value: f64) -> Result<(), ValidationError> {
        match *self {
            Self::Float { min, .. } if value.is_nan() || value < min => {
                Err(ValidationError::new(Requirement::Minimum))
            }
            Self::Float { max, .. } if value > max => {
                Err(ValidationError::new(Requirement::Maximum))
            }
            _ => Ok(()),
        }
    }
}
