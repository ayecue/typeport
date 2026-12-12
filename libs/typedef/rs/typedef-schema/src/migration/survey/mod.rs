mod fills;
mod questions;
mod renames;
mod responses;
mod rules;

pub use fills::FillResolution;
pub(crate) use questions::{ALLOW, CONVERSION_KEY, MAJOR, MANUAL, NONE, UNAVAILABLE};
pub use questions::{MigrationQuestion, ResponseSection, SurveyError};
pub use responses::MigrationResponseTable;

use super::{
    ConversionMode, Direction, FillSource, Rename, Rule, RuleSet, TypeMigration, VersionMigration,
};
use crate::model::Literal;
use crate::versions::VersionedDefinition;

/// The questions of a new major about converting from and to the previous major, and the rules their responses give.
pub struct MigrationSurvey<'a, D: VersionedDefinition> {
    pub(crate) older: &'a D,
    pub(crate) newer: &'a D,
    pub(crate) responses: &'a MigrationResponseTable,
    pub(crate) questions: Vec<MigrationQuestion>,
}

impl<'a, D: VersionedDefinition> MigrationSurvey<'a, D> {
    #[must_use]
    pub fn new(older: &'a D, newer: &'a D, responses: &'a MigrationResponseTable) -> Self {
        Self {
            older,
            newer,
            responses,
            questions: Vec::new(),
        }
    }

    /// Questions whose responses decide later questions come first, so an interactive caller resolves again after responding.
    pub fn resolve(mut self) -> Result<VersionMigration, SurveyError> {
        let renames = self.resolve_renames()?;

        if !self.questions.is_empty() {
            return Err(SurveyError::OpenQuestions(self.questions));
        }

        let mut newer = self.newer.clone();
        let mut rules = VersionMigration {
            renames,
            ..VersionMigration::default()
        };

        super::renames::MigrationApplier::new(&rules)
            .apply_renames(&mut newer)
            .map_err(|reason| Self::create_rename_error(reason))?;

        let (older_schema, newer_schema) = (D::find_schema(self.older), D::find_schema(&newer));
        let rename_rules = VersionMigration::default();
        let migration = TypeMigration::new(older_schema, newer_schema, &rename_rules)
            .map_err(|error| Self::create_rename_error(error.message))?;

        rules.up = self.resolve_rule_set(&migration, Direction::Up)?;
        rules.down = match self.find_response(&Self::create_conversion_question()) {
            Some(response) if response == ALLOW => {
                self.resolve_rule_set(&migration, Direction::Down)?
            }
            Some(response) if response == MANUAL => RuleSet {
                mode: ConversionMode::Manual,
                rules: Vec::new(),
            },
            Some(response) if response == UNAVAILABLE => RuleSet {
                mode: ConversionMode::Unavailable,
                rules: Vec::new(),
            },
            Some(response) => {
                return Err(SurveyError::Response {
                    question: Self::create_conversion_question(),
                    reason: format!("`{response}` is none of the options"),
                });
            }
            None => {
                self.questions.push(Self::create_conversion_question());

                RuleSet::default()
            }
        };

        if self.questions.is_empty() {
            Ok(rules)
        } else {
            Err(SurveyError::OpenQuestions(self.questions))
        }
    }

    pub(crate) fn create_rename_error(reason: String) -> SurveyError {
        SurveyError::Response {
            question: MigrationQuestion {
                section: ResponseSection::Rename,
                key: String::new(),
                text: "renames".to_owned(),
                options: Vec::new(),
            },
            reason,
        }
    }

    /// `constant V`, `copy F` or `map F a=x,b=y`.
    pub fn parse_fill(response: &str) -> Result<FillSource, String> {
        let (operation, operand) = response
            .trim()
            .split_once(' ')
            .ok_or_else(|| format!("`{response}` is none of `constant`, `copy` and `map`"))?;
        let parse_literal = |text: &str| {
            Literal::parse(text.trim()).map_err(|error| format!("`{text}` is not a value: {error}"))
        };

        match operation {
            "constant" => Ok(FillSource::Constant(parse_literal(operand)?)),
            "copy" => Ok(FillSource::Copy(operand.trim().to_owned())),
            "map" => {
                let (field, mappings) = operand
                    .trim()
                    .split_once(' ')
                    .ok_or_else(|| format!("`{response}` names no values to map"))?;
                let values = mappings
                    .split(',')
                    .map(|mapping| {
                        let (from, to) = mapping
                            .split_once('=')
                            .ok_or_else(|| format!("`{mapping}` is not `<value>=<value>`"))?;

                        Ok((parse_literal(from)?, parse_literal(to)?))
                    })
                    .collect::<Result<_, String>>()?;

                Ok(FillSource::Map {
                    field: field.to_owned(),
                    values,
                })
            }
            _ => Err(format!(
                "`{operation}` is none of `constant`, `copy` and `map`"
            )),
        }
    }

    pub(crate) fn create_conversion_question() -> MigrationQuestion {
        MigrationQuestion {
            section: ResponseSection::Down,
            key: CONVERSION_KEY.to_owned(),
            text: "do values of the new major convert down to the previous major?".to_owned(),
            options: vec![ALLOW.to_owned(), MANUAL.to_owned(), UNAVAILABLE.to_owned()],
        }
    }

    pub(crate) fn find_response(&self, question: &MigrationQuestion) -> Option<String> {
        self.responses
            .find(question.section, &question.key)
            .map(str::to_owned)
    }
}
