//! Tags represent `@name(value)` annotations without changing binary layout.

mod as_value_ref;
mod field_metadata;
mod metadata;
mod record_key;
mod tag;
mod value_ref;

pub use as_value_ref::AsValueRef;
pub use field_metadata::FieldMetadata;
pub use metadata::{FieldAccess, Metadata};
pub use record_key::RecordKey;
pub use tag::{Tag, TagField, TagValue};
pub use value_ref::ValueRef;
