use std::fmt::{self, Display, Formatter};

use super::Direction;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResponseSection {
    Rename,
    Up,
    Down,
}

impl ResponseSection {
    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Rename => "rename",
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    #[must_use]
    pub fn from_keyword(keyword: &str) -> Option<Self> {
        [Self::Rename, Self::Up, Self::Down]
            .into_iter()
            .find(|section| section.keyword() == keyword)
    }

    pub(crate) fn from_direction(direction: Direction) -> Self {
        match direction {
            Direction::Up => Self::Up,
            Direction::Down => Self::Down,
        }
    }
}

/// `key` names the item the question is about; `down.conversion` decides whether newer values convert down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationQuestion {
    pub section: ResponseSection,
    pub key: String,
    pub text: String,
    pub options: Vec<String>,
}

impl Display for MigrationQuestion {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "[{}] \"{}\": {} ({})",
            self.section.keyword(),
            self.key,
            self.text,
            self.options.join(" / ")
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SurveyError {
    OpenQuestions(Vec<MigrationQuestion>),
    Response {
        question: MigrationQuestion,
        reason: String,
    },
}

impl std::error::Error for SurveyError {}

impl Display for SurveyError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenQuestions(questions) => {
                writeln!(formatter, "the migration has open questions:")?;
                for question in questions {
                    writeln!(formatter, "  {question}")?;
                }

                Ok(())
            }
            Self::Response { question, reason } => {
                write!(formatter, "{question}: {reason}")
            }
        }
    }
}

pub(crate) const NONE: &str = "none";
pub(crate) const MANUAL: &str = "manual";
pub(crate) const MANUAL_FIELD: &str = "manual field";
pub(crate) const UNAVAILABLE: &str = "unavailable";
pub(crate) const ALLOW: &str = "allow";
pub(crate) const CONVERSION_KEY: &str = "conversion";
pub(crate) const MAJOR: &str = "major";
