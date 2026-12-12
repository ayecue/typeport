use super::Span;
use crate::version::Version;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportRequirement {
    /// `use name;`: the schema's newest version.
    Newest,
    /// `use name M;`: the newest minor of major `M`.
    Major(u16),
    /// `use name M.m;`: version `M.m`.
    Exact(Version),
}

impl ImportRequirement {
    #[must_use]
    pub fn accepts(self, version: Version) -> bool {
        match self {
            Self::Newest => true,
            Self::Major(major) => version.major == major,
            Self::Exact(exact) => version == exact,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub name: String,
    pub requirement: ImportRequirement,
    /// The version the requirement selected, once the import is resolved.
    pub version: Version,
    pub alias: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeOrigin {
    pub schema: String,
    pub version: Version,
}

impl Import {
    #[must_use]
    pub fn qualify(&self, name: &str) -> String {
        match &self.alias {
            Some(alias) => format!("{alias}.{name}"),
            None => name.to_owned(),
        }
    }

    #[must_use]
    pub fn strip_alias(name: &str) -> &str {
        name.rsplit_once('.').map_or(name, |(_, local)| local)
    }

    #[must_use]
    pub fn origin(&self) -> TypeOrigin {
        TypeOrigin {
            schema: self.name.clone(),
            version: self.version,
        }
    }
}
