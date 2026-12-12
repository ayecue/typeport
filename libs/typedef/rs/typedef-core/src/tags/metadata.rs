use super::{FieldMetadata, Tag, ValueRef};

pub trait Metadata {
    const TAGS: &'static [Tag];
    /// In declaration order.
    const FIELDS: &'static [FieldMetadata] = &[];
}

pub trait FieldAccess {
    /// In declaration order.
    fn fields(&self) -> &'static [FieldMetadata];

    fn find_field(&self, name: &str) -> Option<ValueRef<'_>>;
}
