use super::Direction;
use crate::EntryKind;
use crate::model::Literal;

/// Recorded with a major's first version: the conversion from and to the newest minor of the previous major. Recorded
/// with a minor: the `up` fills of the mandatory fields it adds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VersionMigration {
    pub renames: Vec<Rename>,
    pub up: RuleSet,
    pub down: RuleSet,
}

/// The newer item at `path` pairs with the previous major's item named `previous_name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    pub kind: EntryKind,
    pub path: String,
    pub previous_name: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ConversionMode {
    #[default]
    Automatic,
    /// Every type converts with a hand-written method.
    Manual,
    /// Converting fails.
    Unavailable,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RuleSet {
    pub mode: ConversionMode,
    pub rules: Vec<Rule>,
}

/// Paths name items of the direction's source schema, except a fill's, which names a target field.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    Fill {
        path: String,
        source: FillSource,
    },
    /// A member or variant converts to the target's `target`.
    Map {
        path: String,
        target: String,
    },
    Drop {
        path: String,
    },
    Manual {
        path: String,
    },
    Unavailable {
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum FillSource {
    Constant(Literal),
    /// A field of the source struct with the target field's type.
    Copy(String),
    /// A field of the source struct, an enumeration or bool, whose values map to literals.
    Map {
        field: String,
        values: Vec<(Literal, Literal)>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionKind {
    Automatic,
    Manual,
    Unavailable,
}

impl VersionMigration {
    pub const EMPTY: Self = Self {
        renames: Vec::new(),
        up: RuleSet {
            mode: ConversionMode::Automatic,
            rules: Vec::new(),
        },
        down: RuleSet {
            mode: ConversionMode::Automatic,
            rules: Vec::new(),
        },
    };

    #[must_use]
    pub fn find_rule_set(&self, direction: Direction) -> &RuleSet {
        match direction {
            Direction::Up => &self.up,
            Direction::Down => &self.down,
        }
    }

    #[must_use]
    pub fn find_rename(&self, kind: EntryKind, path: &str) -> Option<&Rename> {
        self.renames
            .iter()
            .find(|rename| rename.kind == kind && rename.path == path)
    }
}

impl RuleSet {
    #[must_use]
    pub fn find_fill(&self, path: &str) -> Option<&FillSource> {
        self.rules.iter().find_map(|rule| match rule {
            Rule::Fill {
                path: rule_path,
                source,
            } if rule_path == path => Some(source),
            _ => None,
        })
    }

    #[must_use]
    pub fn find_map(&self, path: &str) -> Option<&str> {
        self.rules.iter().find_map(|rule| match rule {
            Rule::Map {
                path: rule_path,
                target,
            } if rule_path == path => Some(target.as_str()),
            _ => None,
        })
    }

    #[must_use]
    pub fn is_dropped(&self, path: &str) -> bool {
        self.rules
            .iter()
            .any(|rule| matches!(rule, Rule::Drop { path: rule_path } if rule_path == path))
    }

    /// `None` when the type's items decide.
    #[must_use]
    pub fn find_type_kind(&self, path: &str) -> Option<ConversionKind> {
        match self.mode {
            ConversionMode::Manual => return Some(ConversionKind::Manual),
            ConversionMode::Unavailable => return Some(ConversionKind::Unavailable),
            ConversionMode::Automatic => {}
        }

        self.rules.iter().find_map(|rule| match rule {
            Rule::Manual { path: rule_path } if rule_path == path => Some(ConversionKind::Manual),
            Rule::Unavailable { path: rule_path } if rule_path == path => {
                Some(ConversionKind::Unavailable)
            }
            _ => None,
        })
    }

    /// Field-level manual/unavailable rule for a dotted path such as `Struct.field` or `provider.Msg.field`.
    #[must_use]
    pub fn find_field_kind(&self, path: &str) -> Option<ConversionKind> {
        if !path.contains('.') {
            return None;
        }

        self.rules.iter().find_map(|rule| match rule {
            Rule::Manual { path: rule_path } if rule_path == path => Some(ConversionKind::Manual),
            Rule::Unavailable { path: rule_path } if rule_path == path => {
                Some(ConversionKind::Unavailable)
            }
            _ => None,
        })
    }

    #[must_use]
    pub fn is_field_manual(&self, path: &str) -> bool {
        self.find_field_kind(path) == Some(ConversionKind::Manual)
    }

    #[must_use]
    pub fn is_field_unavailable(&self, path: &str) -> bool {
        self.find_field_kind(path) == Some(ConversionKind::Unavailable)
    }
}

impl VersionMigration {
    /// One rule per line.
    #[must_use]
    pub fn format_rules(&self, describe_kind: fn(EntryKind) -> &'static str) -> String {
        let mut lines: Vec<String> = self
            .renames
            .iter()
            .map(|rename| {
                format!(
                    "rename {} {} from {}",
                    describe_kind(rename.kind),
                    rename.path,
                    rename.previous_name
                )
            })
            .collect();

        for (direction, rules) in [(Direction::Up, &self.up), (Direction::Down, &self.down)] {
            let mode = match rules.mode {
                ConversionMode::Automatic => "",
                ConversionMode::Manual => " manual",
                ConversionMode::Unavailable => " unavailable",
            };

            lines.push(format!("{}{mode}", direction.prefix()));
            lines.extend(
                rules
                    .rules
                    .iter()
                    .map(|rule| format!("  {}", rule.format_rule())),
            );
        }

        lines.join("\n") + "\n"
    }
}

impl Rule {
    #[must_use]
    pub fn format_rule(&self) -> String {
        match self {
            Self::Fill { path, source } => format!("fill {path} {}", source.format_source()),
            Self::Map { path, target } => format!("map {path} to {target}"),
            Self::Drop { path } => format!("drop {path}"),
            Self::Manual { path } => format!("manual {path}"),
            Self::Unavailable { path } => format!("unavailable {path}"),
        }
    }
}

impl FillSource {
    #[must_use]
    pub fn write_literal(literal: &Literal) -> String {
        fn write(text: &mut String, literal: &Literal) {
            match literal {
                Literal::Bool(value) => text.push_str(if *value { "true" } else { "false" }),
                Literal::Number(digits) | Literal::Name(digits) => text.push_str(digits),
                Literal::Text(value) => {
                    text.push('"');
                    for char in value.chars() {
                        if matches!(char, '"' | '\\') {
                            text.push('\\');
                        }

                        text.push(char);
                    }

                    text.push('"');
                }
                Literal::Null => text.push_str("null"),
                Literal::List(items) => {
                    text.push('[');
                    for (index, item) in items.iter().enumerate() {
                        if index > 0 {
                            text.push_str(", ");
                        }

                        write(text, item);
                    }

                    text.push(']');
                }
                Literal::Map(entries) => {
                    text.push('{');
                    for (index, (key, value)) in entries.iter().enumerate() {
                        if index > 0 {
                            text.push_str(", ");
                        }

                        write(text, key);
                        text.push_str(": ");
                        write(text, value);
                    }

                    text.push('}');
                }
            }
        }

        let mut text = String::new();

        write(&mut text, literal);

        text
    }

    #[must_use]
    pub fn format_source(&self) -> String {
        match self {
            Self::Constant(literal) => format!("constant {}", Self::write_literal(literal)),
            Self::Copy(field) => format!("copy {field}"),
            Self::Map { field, values } => format!(
                "map {field} {}",
                values
                    .iter()
                    .map(|(from, to)| format!(
                        "{}={}",
                        Self::write_literal(from),
                        Self::write_literal(to)
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}
