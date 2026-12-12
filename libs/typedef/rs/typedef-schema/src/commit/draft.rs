use std::collections::{HashMap, HashSet};

use super::{Entry, EntryKind, HistoryForm};
use crate::migration::FillSource;
use crate::model::{Field, Literal, Payload, TypeKind};
use crate::versions::{Version, VersionedDefinition};

#[derive(Debug, Clone, PartialEq)]
pub struct VersionDraft {
    pub version: Version,
    /// A minor's additions, or every entry of a major.
    pub entries: Vec<Entry>,
    /// Why the change requires a major; `None` for a minor or a first version.
    pub reason: Option<String>,
    /// Of a minor: the mandatory fields it adds without a default, which its migration fills.
    pub fills: Vec<String>,
    /// Of a minor with fills: the major the change is without them.
    pub major: Option<Box<VersionDraft>>,
}

impl VersionDraft {
    #[must_use]
    pub fn form(&self) -> HistoryForm {
        HistoryForm::from_version(self.version)
    }
}

pub struct VersionClassification<'a, D: VersionedDefinition> {
    release: &'a [Entry],
    release_definition: &'a D,
    release_additions: &'a D::AdditionTable,
    release_version: Version,
    model: &'a [Entry],
    model_definition: &'a D,
}

impl<'a, D: VersionedDefinition> VersionClassification<'a, D> {
    #[must_use]
    pub fn new(
        release: (&'a [Entry], &'a D, &'a D::AdditionTable, Version),
        model: (&'a [Entry], &'a D),
    ) -> Self {
        Self {
            release: release.0,
            release_definition: release.1,
            release_additions: release.2,
            release_version: release.3,
            model: model.0,
            model_definition: model.1,
        }
    }

    #[must_use]
    pub fn resolve(&self) -> Option<VersionDraft> {
        let additions = match self.resolve_additions() {
            Ok(additions) => additions,
            Err(reason) => {
                let major = VersionDraft {
                    version: Version::new(self.release_version.major + 1, 0),
                    entries: self.model.to_vec(),
                    reason: Some(reason),
                    fills: Vec::new(),
                    major: None,
                };

                return Some(self.resolve_filled_minor(&major).unwrap_or(major));
            }
        };

        (!additions.is_empty()).then(|| self.create_minor(additions, Vec::new(), None))
    }

    /// The minor the change is when a migration fills the mandatory fields it adds without a default.
    fn resolve_filled_minor(&self, major: &VersionDraft) -> Option<VersionDraft> {
        let fills = self.find_fill_candidates();

        if fills.is_empty() {
            return None;
        }

        let mut model = self.model_definition.clone();

        for path in &fills {
            model.find_field_mut(path)?.fill = Some(FillSource::Constant(Literal::Null));
        }

        let classification = VersionClassification {
            model_definition: &model,
            ..*self
        };
        let additions = classification.resolve_additions().ok()?;

        Some(self.create_minor(additions, fills, Some(Box::new(major.clone()))))
    }

    fn create_minor(
        &self,
        entries: Vec<Entry>,
        fills: Vec<String>,
        major: Option<Box<VersionDraft>>,
    ) -> VersionDraft {
        VersionDraft {
            version: Version::new(self.release_version.major, self.release_version.minor + 1),
            entries,
            reason: None,
            fills,
            major,
        }
    }

    /// Fields the model appends to a struct or variant of the release that are mandatory and have no default.
    fn find_fill_candidates(&self) -> Vec<String> {
        let (release, model) = (
            D::find_schema(self.release_definition),
            D::find_schema(self.model_definition),
        );
        let mut candidates = Vec::new();

        for declaration in model.types() {
            let Some(release_declaration) = release.find_declaration(&declaration.name) else {
                continue;
            };

            match (&release_declaration.kind, &declaration.kind) {
                (
                    TypeKind::Struct {
                        fields: release_fields,
                        ..
                    },
                    TypeKind::Struct { fields, .. },
                ) => Self::collect_fill_candidates(
                    &declaration.name,
                    release_fields,
                    fields,
                    &mut candidates,
                ),
                (TypeKind::Union(release_variants), TypeKind::Union(variants)) => {
                    for variant in variants {
                        let release_payload = release_variants
                            .iter()
                            .find(|item| item.name == variant.name)
                            .map(|item| &item.payload);

                        if let (Some(Payload::Fields(release_fields)), Payload::Fields(fields)) =
                            (release_payload, &variant.payload)
                        {
                            Self::collect_fill_candidates(
                                &format!("{}.{}", declaration.name, variant.name),
                                release_fields,
                                fields,
                                &mut candidates,
                            );
                        }
                    }
                }
                _ => {}
            }
        }

        candidates
    }

    fn collect_fill_candidates(
        path: &str,
        release_fields: &[Field],
        fields: &[Field],
        candidates: &mut Vec<String>,
    ) {
        candidates.extend(
            fields
                .iter()
                .skip(release_fields.len())
                .filter(|field| !field.optional && !field.flatten && field.default.is_none())
                .map(|field| format!("{path}.{}", field.name)),
        );
    }

    fn resolve_additions(&self) -> Result<Vec<Entry>, String> {
        let mut model_counts: HashMap<String, usize> = HashMap::new();

        for entry in self.model {
            *model_counts.entry(entry.to_json().to_string()).or_default() += 1;
        }

        let mut changed_settings = Vec::new();

        for entry in self.release {
            if D::is_setting(entry.kind) {
                match self.find_model_setting(entry) {
                    Some(model) if model == entry => {}
                    Some(model) => changed_settings.push(model.clone()),
                    None => return Err(format!("removes `{}`", entry.path)),
                }

                continue;
            }

            let count = model_counts.entry(entry.to_json().to_string()).or_default();

            if *count == 0 {
                return Err(self.describe_change(entry));
            }

            *count -= 1;
        }

        let release_paths: HashSet<&str> = self
            .release
            .iter()
            .filter(|entry| entry.kind != EntryKind::TAG_VALUE)
            .map(|entry| entry.path.as_str())
            .collect();
        let mut additions = Vec::new();

        for entry in self.model {
            if D::is_setting(entry.kind) {
                if !self
                    .release
                    .iter()
                    .any(|release| release.kind == entry.kind && release.path == entry.path)
                {
                    additions.push(entry.clone());
                }

                continue;
            }

            let count = model_counts.entry(entry.to_json().to_string()).or_default();

            if *count == 0 {
                continue;
            }

            *count -= 1;
            if entry.kind == EntryKind::TAG_VALUE && release_paths.contains(entry.path.as_str()) {
                return Err(format!(
                    "adds the versioned tag `@{}` to `{}`",
                    entry.attribute(0).as_str().unwrap_or_default(),
                    entry.path
                ));
            }

            additions.push(entry.clone());
        }

        self.compare()?;
        changed_settings.extend(additions);

        Ok(changed_settings)
    }

    fn find_model_setting(&self, entry: &Entry) -> Option<&'a Entry> {
        self.model
            .iter()
            .find(|model| model.kind == entry.kind && model.path == entry.path)
    }

    fn compare(&self) -> Result<D::AdditionTable, String> {
        D::compare(
            self.release_definition,
            self.release_additions,
            self.model_definition,
            self.release_version.minor + 1,
        )
        .map_err(|error| error.message)
    }

    fn describe_change(&self, entry: &Entry) -> String {
        let has_model_entry = self
            .model
            .iter()
            .any(|model| model.kind == entry.kind && model.path == entry.path);

        if entry.kind == EntryKind::TAG_VALUE {
            let tag = entry.attribute(0).as_str().unwrap_or_default();

            return if has_model_entry {
                format!("changes the versioned tag `@{tag}` of `{}`", entry.path)
            } else {
                format!("removes the versioned tag `@{tag}` of `{}`", entry.path)
            };
        }

        if !has_model_entry {
            return format!("removes `{}`", entry.path);
        }

        self.compare()
            .err()
            .unwrap_or_else(|| format!("changes `{}`", entry.path))
    }
}
