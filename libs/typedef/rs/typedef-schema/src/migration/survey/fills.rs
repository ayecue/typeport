#[derive(Debug, Clone, PartialEq)]
pub enum FillResolution {
    Minor(VersionMigration),
    Major,
}

use std::collections::HashSet;

use super::{
    ConversionMode, Direction, FillSource, MAJOR, MigrationQuestion, MigrationSurvey,
    ResponseSection, Rule, RuleSet, SurveyError, TypeMigration, VersionMigration,
};
use crate::model::{Field, Payload, Schema, TypeKind, TypeShape};
use crate::versions::VersionedDefinition;

impl<D: VersionedDefinition> MigrationSurvey<'_, D> {
    /// For a minor adding the mandatory fields `paths` without a default: reads only fields older minors declare
    /// without a default, and maps every value of an enumeration or bool field.
    pub fn resolve_fills(mut self, paths: &[String]) -> Result<FillResolution, SurveyError> {
        let (older, newer) = (D::find_schema(self.older), D::find_schema(self.newer));
        let rename_rules = VersionMigration::default();
        let migration = TypeMigration::new(older, newer, &rename_rules)
            .map_err(|error| Self::create_rename_error(error.message))?;
        let mut rules = Vec::new();

        for path in paths {
            let (parent, name) = path.rsplit_once('.').unwrap_or((path.as_str(), ""));
            let question = MigrationQuestion {
                section: ResponseSection::Up,
                key: path.clone(),
                text: format!(
                    "`{path}` is mandatory and has no default; which value do values of older minors get, or does the change take a major?"
                ),
                options: vec![
                    "constant <value>".to_owned(),
                    format!("copy <field of {parent}>"),
                    format!("map <field of {parent}> <value>=<value>,..."),
                    MAJOR.to_owned(),
                ],
            };
            let Some(response) = self.find_response(&question) else {
                self.questions.push(question);
                continue;
            };

            if response == MAJOR {
                return Ok(FillResolution::Major);
            }

            let source = Self::parse_fill(&response).map_err(|reason| SurveyError::Response {
                question: question.clone(),
                reason,
            })?;
            let older_fields = Self::find_fields(older, parent);
            let field = Self::find_fields(newer, parent)
                .into_iter()
                .find(|field| field.name == name)
                .expect("a fill candidate is a field of the model");

            if !Self::is_minor_fill(&migration, &source, field, &older_fields) {
                return Err(SurveyError::Response {
                    question,
                    reason: format!(
                        "`{response}` doesn't give `{name}` a value of its type from a field without a default that `{parent}` declares, mapping every value"
                    ),
                });
            }

            rules.push(Rule::Fill {
                path: path.clone(),
                source,
            });
        }

        if !self.questions.is_empty() {
            return Err(SurveyError::OpenQuestions(self.questions));
        }

        Ok(FillResolution::Minor(VersionMigration {
            up: RuleSet {
                mode: ConversionMode::Automatic,
                rules,
            },
            ..VersionMigration::default()
        }))
    }

    fn find_fields<'s>(schema: &'s Schema, path: &str) -> Vec<&'s Field> {
        let (declaration, variant) = path
            .split_once('.')
            .map_or((path, None), |(declaration, variant)| {
                (declaration, Some(variant))
            });
        let Some(declaration) = schema.find_declaration(declaration) else {
            return Vec::new();
        };

        match (&declaration.kind, variant) {
            (TypeKind::Struct { .. }, None) => schema.resolve_struct_fields(declaration),
            (TypeKind::Union(variants), Some(variant)) => variants
                .iter()
                .find(|item| item.name == variant)
                .map_or_else(Vec::new, |variant| match &variant.payload {
                    Payload::Fields(fields) => fields.iter().collect(),
                    _ => Vec::new(),
                }),
            _ => Vec::new(),
        }
    }

    fn is_minor_fill(
        migration: &TypeMigration<'_>,
        source: &FillSource,
        field: &Field,
        older_fields: &[&Field],
    ) -> bool {
        let read_field = match source {
            FillSource::Constant(_) => None,
            FillSource::Copy(name) | FillSource::Map { field: name, .. } => older_fields
                .iter()
                .find(|candidate| candidate.name == *name),
        };
        let is_readable = read_field.is_none_or(|read_field| {
            !read_field.optional && read_field.default.is_none() && read_field.fill.is_none()
        });
        let is_exhaustive = match (source, read_field) {
            (FillSource::Map { values, .. }, Some(read_field)) => {
                let map_keys: HashSet<String> = values
                    .iter()
                    .filter_map(|(from, _)| {
                        migration
                            .older()
                            .resolve_value(from, &read_field.ty)
                            .ok()
                            .map(|value| value.to_canonical())
                    })
                    .collect();

                if map_keys.len() != values.len() {
                    return false;
                }

                match migration.older().resolve_shape(&read_field.ty) {
                    TypeShape::Bool => map_keys.len() == 2,
                    TypeShape::Enumeration(name) => migration
                        .older()
                        .find_declaration(name)
                        .is_some_and(|declaration| match &declaration.kind {
                            TypeKind::Enumeration(members) => members.len() == map_keys.len(),
                            _ => false,
                        }),
                    _ => false,
                }
            }
            _ => true,
        };

        is_readable
            && is_exhaustive
            && migration.is_valid_fill(Direction::Up, source, field, older_fields)
    }
}
