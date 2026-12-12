use super::{MigrationQuestion, MigrationSurvey, NONE, Rename, ResponseSection, SurveyError};
use crate::commit::EntryKind;
use crate::model::{Field, Payload, Renamable, TypeDeclaration, TypeKind};
use crate::versions::VersionedDefinition;

impl<D: VersionedDefinition> MigrationSurvey<'_, D> {
    pub(crate) fn resolve_renames(&mut self) -> Result<Vec<Rename>, SurveyError> {
        let (older, newer) = (D::find_schema(self.older), D::find_schema(self.newer));
        let mut renames = Vec::new();
        let removed_types: Vec<&TypeDeclaration> = older
            .types()
            .iter()
            .filter(|declaration| newer.find_declaration(&declaration.name).is_none())
            .collect();
        let added_types: Vec<&TypeDeclaration> = newer
            .types()
            .iter()
            .filter(|declaration| older.find_declaration(&declaration.name).is_none())
            .collect();
        let mut type_pairs: Vec<(&TypeDeclaration, &TypeDeclaration)> = older
            .types()
            .iter()
            .filter_map(|declaration| {
                Some((declaration, newer.find_declaration(&declaration.name)?))
            })
            .collect();

        for older_type in removed_types {
            let candidates: Vec<&TypeDeclaration> = added_types
                .iter()
                .copied()
                .filter(|newer_type| Self::is_same_kind(&older_type.kind, &newer_type.kind))
                .collect();

            if let Some(newer_type) = self.query_rename(&older_type.name, &candidates)? {
                renames.push(Rename {
                    kind: Self::find_type_kind(&newer_type.kind),
                    path: newer_type.name.clone(),
                    previous_name: older_type.name.clone(),
                });
                type_pairs.push((older_type, newer_type));
            }
        }

        for (older_declaration, newer_declaration) in type_pairs {
            self.resolve_item_renames(older_declaration, newer_declaration, &mut renames)?;
        }

        for (kind, older_path, candidates) in D::find_extension_renames(self.older, self.newer) {
            let candidate_names: Vec<&str> = candidates.iter().map(String::as_str).collect();

            if let Some(name) = self.query_name_rename(&older_path, &candidate_names)? {
                let parent = older_path.rsplit_once('.').map(|(parent, _)| parent);

                renames.push(Rename {
                    kind,
                    path: parent.map_or_else(|| name.clone(), |parent| format!("{parent}.{name}")),
                    previous_name: older_path
                        .rsplit_once('.')
                        .map_or(older_path.as_str(), |(_, name)| name)
                        .to_owned(),
                });
            }
        }

        Ok(renames)
    }

    fn resolve_item_renames(
        &mut self,
        older: &TypeDeclaration,
        newer: &TypeDeclaration,
        renames: &mut Vec<Rename>,
    ) -> Result<(), SurveyError> {
        match (&older.kind, &newer.kind) {
            (
                TypeKind::Struct {
                    fields: older_fields,
                    ..
                },
                TypeKind::Struct {
                    fields: newer_fields,
                    ..
                },
            ) => self.resolve_field_renames(
                (&older.name, older_fields),
                (&newer.name, newer_fields),
                renames,
            ),
            (TypeKind::Union(older_variants), TypeKind::Union(newer_variants)) => {
                self.resolve_list_renames(
                    EntryKind::VARIANT,
                    (&older.name, older_variants),
                    (&newer.name, newer_variants),
                    renames,
                )?;

                for older_variant in older_variants {
                    let newer_name = renames
                        .iter()
                        .find(|rename| {
                            rename.kind == EntryKind::VARIANT
                                && rename.previous_name == older_variant.name
                                && rename.path.starts_with(&format!("{}.", newer.name))
                        })
                        .map_or(older_variant.name.as_str(), |rename| {
                            rename.path.rsplit_once('.').map_or("", |(_, name)| name)
                        });
                    let newer_variant = newer_variants.iter().find(|item| item.name == newer_name);

                    if let (Payload::Fields(older_fields), Some(Payload::Fields(newer_fields))) = (
                        &older_variant.payload,
                        newer_variant.map(|variant| &variant.payload),
                    ) {
                        self.resolve_field_renames(
                            (
                                &format!("{}.{}", older.name, older_variant.name),
                                older_fields,
                            ),
                            (&format!("{}.{newer_name}", newer.name), newer_fields),
                            renames,
                        )?;
                    }
                }

                Ok(())
            }
            (TypeKind::Enumeration(older_members), TypeKind::Enumeration(newer_members)) => self
                .resolve_list_renames(
                    EntryKind::MEMBER,
                    (&older.name, older_members),
                    (&newer.name, newer_members),
                    renames,
                ),
            _ => Ok(()),
        }
    }

    fn resolve_field_renames(
        &mut self,
        older: (&str, &[Field]),
        newer: (&str, &[Field]),
        renames: &mut Vec<Rename>,
    ) -> Result<(), SurveyError> {
        self.resolve_list_renames(EntryKind::FIELD, older, newer, renames)
    }

    fn resolve_list_renames<T: Renamable>(
        &mut self,
        kind: EntryKind,
        (older_path, older): (&str, &[T]),
        (newer_path, newer): (&str, &[T]),
        renames: &mut Vec<Rename>,
    ) -> Result<(), SurveyError> {
        let new_names: Vec<&str> = newer
            .iter()
            .map(Renamable::name)
            .filter(|name| older.iter().all(|item| item.name() != *name))
            .collect();

        for older_item in older.iter().filter(|item| {
            newer
                .iter()
                .all(|newer_item| newer_item.name() != item.name())
        }) {
            let path = format!("{older_path}.{}", older_item.name());

            if let Some(name) = self.query_name_rename(&path, &new_names)? {
                renames.push(Rename {
                    kind,
                    path: format!("{newer_path}.{name}"),
                    previous_name: older_item.name().to_owned(),
                });
            }
        }

        Ok(())
    }

    fn query_rename<'d>(
        &mut self,
        name: &str,
        candidates: &[&'d TypeDeclaration],
    ) -> Result<Option<&'d TypeDeclaration>, SurveyError> {
        let names: Vec<&str> = candidates.iter().map(|item| item.name.as_str()).collect();
        let Some(response) = self.query_name_rename(name, &names)? else {
            return Ok(None);
        };

        Ok(candidates
            .iter()
            .copied()
            .find(|item| item.name == response))
    }

    fn query_name_rename(
        &mut self,
        path: &str,
        candidates: &[&str],
    ) -> Result<Option<String>, SurveyError> {
        if candidates.is_empty() {
            return Ok(None);
        }

        let mut options: Vec<String> = candidates.iter().map(|name| (*name).to_owned()).collect();

        options.push(NONE.to_owned());

        let question = MigrationQuestion {
            section: ResponseSection::Rename,
            key: path.to_owned(),
            text: format!("`{path}` was removed; is one of the added items its rename?"),
            options,
        };

        match self.find_response(&question) {
            None => {
                self.questions.push(question);

                Ok(None)
            }
            Some(response) if response == NONE => Ok(None),
            Some(response) if candidates.contains(&response.as_str()) => Ok(Some(response)),
            Some(response) => Err(SurveyError::Response {
                question,
                reason: format!("`{response}` is none of the options"),
            }),
        }
    }

    fn is_same_kind(left: &TypeKind, right: &TypeKind) -> bool {
        std::mem::discriminant(left) == std::mem::discriminant(right)
    }

    fn find_type_kind(kind: &TypeKind) -> EntryKind {
        match kind {
            TypeKind::Struct { .. } => EntryKind::STRUCT,
            TypeKind::Union(_) => EntryKind::UNION,
            TypeKind::Enumeration(_) => EntryKind::ENUMERATION,
        }
    }
}
