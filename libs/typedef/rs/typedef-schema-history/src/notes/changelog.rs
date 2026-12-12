use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::{Entry, EntryKind, HistoryDefinition, VersionReplay};

/// `M.notes`: per version of major `M`, what it adds, changes or removes; the first model lists its declarations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MajorChangelog {
    pub major: u16,
    text: String,
}

impl MajorChangelog {
    pub const EXTENSION: &'static str = "notes";

    #[must_use]
    pub fn new(major: u16) -> Self {
        Self {
            major,
            text: String::new(),
        }
    }

    #[must_use]
    pub fn file_name(major: u16) -> String {
        format!("{major}.{}", Self::EXTENSION)
    }

    #[must_use]
    pub fn parse_file_name(name: &str) -> Option<u16> {
        let (stem, extension) = name.rsplit_once('.')?;

        (extension == Self::EXTENSION)
            .then(|| stem.parse().ok())
            .flatten()
    }

    pub fn add_version<D: HistoryDefinition>(
        &mut self,
        previous: Option<&VersionReplay>,
        version: &VersionReplay,
    ) {
        if !self.text.is_empty() {
            self.text.push('\n');
        }

        let state = if version.lock.is_some() {
            ""
        } else {
            " (open)"
        };
        let _ = writeln!(self.text, "# {}{state}\n", version.version);
        let lines = match previous {
            Some(previous) => Self::compare::<D>(&previous.entries, &version.entries),
            None => version
                .entries
                .iter()
                .filter(|entry| entry.parent_path().is_none())
                .map(|entry| Self::format_line::<D>('+', entry))
                .collect(),
        };

        if lines.is_empty() {
            self.text.push_str("no changes\n");
        }

        for line in lines {
            let _ = writeln!(self.text, "{line}");
        }

        if let Some(migration) = &version.migration {
            let _ = write!(
                self.text,
                "\nmigration\n{}",
                migration.format_rules(D::describe_kind)
            );
        }
    }

    #[must_use]
    pub fn into_text(self) -> String {
        self.text
    }

    fn compare<D: HistoryDefinition>(older: &[Entry], newer: &[Entry]) -> Vec<String> {
        let index = |entries: &'_ [Entry]| -> BTreeMap<(EntryKind, String), Entry> {
            entries
                .iter()
                .map(|entry| ((entry.kind, entry.path.clone()), entry.clone()))
                .collect()
        };
        let older_index = index(older);
        let newer_index = index(newer);
        let mut lines = Vec::new();

        for entry in older {
            if !newer_index.contains_key(&(entry.kind, entry.path.clone())) {
                lines.push(Self::format_line::<D>('-', entry));
            }
        }

        for entry in newer {
            match older_index.get(&(entry.kind, entry.path.clone())) {
                None => lines.push(Self::format_line::<D>('+', entry)),
                Some(current) if current.attributes != entry.attributes => {
                    lines.push(Self::format_line::<D>('~', entry));
                }
                Some(_) => {}
            }
        }

        lines
    }

    fn format_line<D: HistoryDefinition>(sign: char, entry: &Entry) -> String {
        format!("{sign} {} {}", D::describe_kind(entry.kind), entry.path)
    }
}
