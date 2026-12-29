use super::{
    ConversionMode, Direction, MANUAL, MANUAL_FIELD, MigrationQuestion, MigrationSurvey,
    ResponseSection, Rule, RuleSet, SurveyError, TypeMigration, UNAVAILABLE,
};
use crate::model::{Field, Payload, TypeKind};
use crate::versions::VersionedDefinition;

impl<D: VersionedDefinition> MigrationSurvey<'_, D> {
    pub(crate) fn resolve_rule_set(
        &mut self,
        migration: &TypeMigration<'_>,
        direction: Direction,
    ) -> Result<RuleSet, SurveyError> {
        let (source, target) = (
            migration.resolve_source(direction),
            migration.resolve_target(direction),
        );
        let mut rules = Vec::new();

        for declaration in source.types() {
            let Some(counterpart) = migration.find_counterpart(direction, &declaration.name) else {
                continue;
            };

            match (&declaration.kind, &counterpart.kind) {
                (TypeKind::Struct { .. }, TypeKind::Struct { .. }) => self.resolve_field_rules(
                    migration,
                    direction,
                    (
                        &declaration.name,
                        &source.resolve_struct_fields(declaration),
                    ),
                    (
                        &counterpart.name,
                        &target.resolve_struct_fields(counterpart),
                    ),
                    &declaration.name,
                    &mut rules,
                )?,
                (TypeKind::Union(from_variants), TypeKind::Union(to_variants)) => {
                    for variant in from_variants {
                        let pair = TypeMigration::find_pair(direction, variant, to_variants);
                        let pair = match pair {
                            Some(pair) => pair,
                            None => {
                                let names: Vec<&str> =
                                    to_variants.iter().map(|item| item.name.as_str()).collect();

                                match self.query_map(
                                    direction,
                                    &format!("{}.{}", declaration.name, variant.name),
                                    &declaration.name,
                                    &names,
                                    &mut rules,
                                )? {
                                    Some(name) => to_variants
                                        .iter()
                                        .find(|item| item.name == name)
                                        .expect("an option is a variant"),
                                    None => continue,
                                }
                            }
                        };

                        if let (Payload::Fields(from_fields), Payload::Fields(to_fields)) =
                            (&variant.payload, &pair.payload)
                        {
                            self.resolve_field_rules(
                                migration,
                                direction,
                                (
                                    &format!("{}.{}", declaration.name, variant.name),
                                    &from_fields.iter().collect::<Vec<_>>(),
                                ),
                                (
                                    &format!("{}.{}", counterpart.name, pair.name),
                                    &to_fields.iter().collect::<Vec<_>>(),
                                ),
                                &declaration.name,
                                &mut rules,
                            )?;
                        }
                    }
                }
                (TypeKind::Enumeration(from_members), TypeKind::Enumeration(to_members)) => {
                    let names: Vec<&str> =
                        to_members.iter().map(|item| item.name.as_str()).collect();

                    for member in from_members {
                        if TypeMigration::find_pair(direction, member, to_members).is_none() {
                            self.query_map(
                                direction,
                                &format!("{}.{}", declaration.name, member.name),
                                &declaration.name,
                                &names,
                                &mut rules,
                            )?;
                        }
                    }
                }
                _ => {}
            }
        }

        Ok(RuleSet {
            mode: ConversionMode::Automatic,
            rules,
        })
    }

    fn resolve_field_rules(
        &mut self,
        migration: &TypeMigration<'_>,
        direction: Direction,
        (from_path, from): (&str, &[&Field]),
        (to_path, to): (&str, &[&Field]),
        type_path: &str,
        rules: &mut Vec<Rule>,
    ) -> Result<(), SurveyError> {
        let alignment = TypeMigration::pair_fields(direction, from, to);
        let is_omittable = |field: &Field| field.optional || field.default.is_some();

        for field in alignment.source_only {
            if !is_omittable(field) {
                rules.push(Rule::Drop {
                    path: format!("{from_path}.{}", field.name),
                });
            }
        }

        for field in alignment.target_only {
            if is_omittable(field) {
                continue;
            }

            let path = format!("{to_path}.{}", field.name);
            let question = MigrationQuestion {
                section: ResponseSection::from_direction(direction),
                key: path.clone(),
                text: format!(
                    "`{path}` is mandatory and has no default; which value does converting {} give it?",
                    direction.prefix()
                ),
                options: vec![
                    "constant <value>".to_owned(),
                    format!("copy <field of {from_path}>"),
                    format!("map <field of {from_path}> <value>=<value>,..."),
                    MANUAL_FIELD.to_owned(),
                    MANUAL.to_owned(),
                    UNAVAILABLE.to_owned(),
                ],
            };
            let Some(response) = self.find_response(&question) else {
                self.questions.push(question);
                continue;
            };

            match response.as_str() {
                MANUAL_FIELD => rules.push(Rule::Manual { path }),
                MANUAL => rules.push(Rule::Manual {
                    path: type_path.to_owned(),
                }),
                UNAVAILABLE => rules.push(Rule::Unavailable {
                    path: type_path.to_owned(),
                }),
                _ => {
                    let source =
                        Self::parse_fill(&response).map_err(|reason| SurveyError::Response {
                            question: question.clone(),
                            reason,
                        })?;

                    if !migration.is_valid_fill(direction, &source, field, from) {
                        return Err(SurveyError::Response {
                            question,
                            reason: format!(
                                "`{response}` doesn't give `{}` a value of its type from `{from_path}`",
                                field.name
                            ),
                        });
                    }

                    rules.push(Rule::Fill { path, source });
                }
            }
        }

        Ok(())
    }

    fn query_map(
        &mut self,
        direction: Direction,
        path: &str,
        type_path: &str,
        targets: &[&str],
        rules: &mut Vec<Rule>,
    ) -> Result<Option<String>, SurveyError> {
        let mut options: Vec<String> = targets.iter().map(|name| (*name).to_owned()).collect();

        options.extend([MANUAL.to_owned(), UNAVAILABLE.to_owned()]);

        let question = MigrationQuestion {
            section: ResponseSection::from_direction(direction),
            key: path.to_owned(),
            text: format!(
                "`{path}` has no counterpart; which item does converting {} give it?",
                direction.prefix()
            ),
            options,
        };
        let Some(response) = self.find_response(&question) else {
            self.questions.push(question);

            return Ok(None);
        };

        match response.as_str() {
            MANUAL => {
                rules.push(Rule::Manual {
                    path: type_path.to_owned(),
                });

                Ok(None)
            }
            UNAVAILABLE => {
                rules.push(Rule::Unavailable {
                    path: type_path.to_owned(),
                });

                Ok(None)
            }
            name if targets.contains(&name) => {
                rules.push(Rule::Map {
                    path: path.to_owned(),
                    target: name.to_owned(),
                });

                Ok(Some(name.to_owned()))
            }
            _ => Err(SurveyError::Response {
                question,
                reason: format!("`{response}` is none of the options"),
            }),
        }
    }
}
