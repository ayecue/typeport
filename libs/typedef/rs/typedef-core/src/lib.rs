mod migration;
mod tags;
mod validation;
mod values;

pub use migration::error::MigrationError;
pub use tags::{
    AsValueRef, FieldAccess, FieldMetadata, Metadata, RecordKey, Tag, TagField, TagValue, ValueRef,
};
pub use validation::{Pattern, Requirement, Validatable, Validation, ValidationError};
pub use values::member_error::MemberTextError;
pub use values::{Bytes, Fixed32, Fixed64};

/// Code generated for the runtime contract 0.1 refers to this constant, so a runtime without it fails to compile.
pub const GENERATED_CODE_0_1: () = ();
