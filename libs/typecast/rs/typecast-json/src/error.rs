use std::fmt::{self, Display, Formatter};

use typedef_core::ValidationError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EncodeFailure {
    #[error("a number is NaN or infinite, which JSON can't represent")]
    NonFinite,
    #[error("the minor written does not declare the value")]
    Unavailable,
    #[error("a value of a type without values")]
    Uninhabited,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeFailure {
    #[error("the input isn't UTF-8")]
    InvalidUtf8,
    #[error("{0}")]
    Syntax(&'static str),
    #[error("value nesting exceeds {0} levels")]
    Depth(usize),
    #[error("expected {target}, not {actual}")]
    TypeMismatch {
        target: &'static str,
        actual: &'static str,
    },
    #[error("the number is out of range")]
    NumberRange,
    #[error("the string isn't base64")]
    Base64,
    #[error("the field `{0}` is missing")]
    MissingField(&'static str),
    #[error("a union value is an object with exactly one entry, named after its variant")]
    VariantCount,
    #[error("`{variant}` isn't a variant of `{name}`")]
    UnknownVariant { variant: String, name: &'static str },
    #[error("`{member}` isn't a member of `{name}`{}", MemberList(members))]
    UnknownMember {
        member: String,
        name: &'static str,
        members: &'static [&'static str],
    },
    #[error("`{field}` isn't a field of `{name}`")]
    UnknownField { field: String, name: &'static str },
    #[error("a value of a type without values")]
    Uninhabited,
}

/// `path` such as `programs[1].name`; `line` and `column` start at 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub path: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("a value couldn't be encoded: {0}")]
    Encode(EncodeFailure),
    #[error("{location}: {failure}")]
    Decode {
        failure: DecodeFailure,
        location: Location,
    },
    #[error("{}", Self::describe_invalid(error, location.as_ref(), description))]
    Invalid {
        error: ValidationError,
        location: Option<Location>,
        description: String,
    },
}

impl Error {
    fn describe_invalid(
        error: &ValidationError,
        location: Option<&Location>,
        description: &str,
    ) -> String {
        match location {
            Some(location) => format!("{location}: {description}"),
            None => format!("a value doesn't meet its requirement: {error}"),
        }
    }
}

impl From<ValidationError> for Error {
    fn from(error: ValidationError) -> Self {
        Self::Invalid {
            description: error.requirement.to_string(),
            error,
            location: None,
        }
    }
}

impl Display for Location {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            write!(formatter, "line {}, column {}", self.line, self.column)
        } else {
            write!(
                formatter,
                "`{}` at line {}, column {}",
                self.path, self.line, self.column
            )
        }
    }
}

struct MemberList(&'static [&'static str]);

impl MemberList {
    const LIMIT: usize = 10;
}

impl std::fmt::Display for MemberList {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0.len() > Self::LIMIT {
            return Ok(());
        }

        formatter.write_str("; the members are ")?;

        for (index, member) in self.0.iter().enumerate() {
            if index > 0 {
                formatter.write_str(", ")?;
            }

            write!(formatter, "`{member}`")?;
        }

        Ok(())
    }
}
