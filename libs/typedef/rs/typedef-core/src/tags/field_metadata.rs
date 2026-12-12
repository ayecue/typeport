use super::Tag;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldMetadata {
    pub name: &'static str,
    pub tags: &'static [Tag],
}

impl FieldMetadata {
    #[must_use]
    pub fn find_by_tag<'f>(fields: &'f [Self], tag: &str) -> Option<&'f Self> {
        fields
            .iter()
            .find(|field| Tag::find(field.tags, tag).is_some())
    }
}
