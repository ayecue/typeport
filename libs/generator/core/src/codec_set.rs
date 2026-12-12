use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodecSet {
    names: BTreeSet<String>,
}

impl CodecSet {
    #[must_use]
    pub fn new<N: Into<String>>(names: impl IntoIterator<Item = N>) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
        }
    }

    pub fn parse(names: &[String]) -> Result<Self, String> {
        let mut codecs = Self::default();

        for name in names {
            if !codecs.names.insert(name.clone()) {
                return Err(format!("the codec `{name}` is listed twice"));
            }
        }

        Ok(codecs)
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }
}
