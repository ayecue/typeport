use serde_json::Value as Json;
pub use typedef_schema_definition::EntryKind;

/// A history entry: `[kind, path, ...attributes]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub kind: EntryKind,
    /// Dot-separated: `Animal`, `Animal.weight`, `Reading.Measured`.
    pub path: String,
    pub attributes: Vec<Json>,
}

impl Entry {
    #[must_use]
    pub fn new(kind: EntryKind, path: impl Into<String>, attributes: Vec<Json>) -> Self {
        Self {
            kind,
            path: path.into(),
            attributes,
        }
    }

    #[must_use]
    pub fn parent_path(&self) -> Option<&str> {
        self.path.rsplit_once('.').map(|(parent, _)| parent)
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.path
            .rsplit_once('.')
            .map_or(self.path.as_str(), |(_, name)| name)
    }

    #[must_use]
    pub fn attribute(&self, index: usize) -> &Json {
        self.attributes.get(index).unwrap_or(&Json::Null)
    }

    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut items = Vec::with_capacity(self.attributes.len() + 2);

        items.push(Json::from(self.kind.0));
        items.push(Json::from(self.path.clone()));
        items.extend(self.attributes.iter().cloned());

        Json::Array(items)
    }

    #[must_use]
    pub fn from_json(json: &Json) -> Option<Self> {
        let items = json.as_array()?;
        let kind = u8::try_from(items.first()?.as_u64()?).ok()?;
        let path = items.get(1)?.as_str()?.to_owned();

        Some(Self {
            kind: EntryKind(kind),
            path,
            attributes: items[2..].to_vec(),
        })
    }
}
