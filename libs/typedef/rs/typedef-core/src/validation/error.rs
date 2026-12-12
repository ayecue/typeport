use std::fmt::{self, Display, Formatter};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Requirement {
    MinLength,
    MaxLength,
    /// Also reported for NaN.
    Minimum,
    Maximum,
    Pattern,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{requirement} at {path:?}")]
pub struct ValidationError {
    /// Field, list item or record entry indices, outermost first; empty for the validated value itself.
    pub path: Vec<u32>,
    pub requirement: Requirement,
}

impl ValidationError {
    #[must_use]
    pub fn new(requirement: Requirement) -> Self {
        Self {
            path: Vec::new(),
            requirement,
        }
    }

    #[must_use]
    pub fn prepend_position(mut self, position: usize) -> Self {
        self.path
            .insert(0, u32::try_from(position).unwrap_or(u32::MAX));

        self
    }
}

impl Requirement {
    #[must_use]
    pub fn describe_bound(self, bound: impl Display) -> String {
        match self {
            Self::MinLength => format!("fewer bytes, items or entries than the {bound} required"),
            Self::MaxLength => format!("more bytes, items or entries than the {bound} allowed"),
            Self::Minimum => format!("below the minimum of {bound}"),
            Self::Maximum => format!("above the maximum of {bound}"),
            Self::Pattern => self.to_string(),
        }
    }
}

impl Display for Requirement {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::MinLength => "fewer bytes, items or entries than required",
            Self::MaxLength => "more bytes, items or entries than allowed",
            Self::Minimum => "below the minimum",
            Self::Maximum => "above the maximum",
            Self::Pattern => "doesn't match the pattern",
        })
    }
}
