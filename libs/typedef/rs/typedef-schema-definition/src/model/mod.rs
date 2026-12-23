mod builder;
mod docs;
mod ids;
mod import;
mod literal;
mod names;
mod overlay;
mod pattern;
mod renamable;
mod requirement_table;
mod requirements;
mod schema;
mod shape;
mod tags;
mod types;

pub use builder::SchemaBuilder;
pub use docs::{DocumentationRef, Span};
pub use ids::{FieldId, MemberId, VariantId};
pub use import::{Import, ImportRequirement, TypeOrigin};
pub use literal::{Constant, Literal, LiteralError, Value};
pub use names::Name;
pub use overlay::{OVERLAY_SUFFIX, OverlayChange};
pub use pattern::{PatternError, PatternTable};
pub use renamable::Renamable;
pub use requirement_table::RequirementTable;
pub use requirements::{Length, Range, StringRequirements};
pub use schema::Schema;
pub use shape::TypeShape;
pub use tags::{
    ExtensionPlace, JSON_NAME_TAG, KEBAB_CASE_TAG, LOWER_CASE_TAG, OVERLAY_TAG, TYPEDEF_SCHEMA,
    TYPEDEF_VERSION, Tag, TagDeclaration, TagList, TagPlace,
};
pub use types::{
    Field, Member, NumberKind, Payload, StringEncoding, TypeDeclaration, TypeKind, TypeRef, Variant,
};

macro_rules! impl_span {
    ($($declaration:ty),* $(,)?) => {
        $(
            impl $declaration {
                #[must_use]
                pub fn span(&self) -> Span {
                    self.span
                }
            }
        )*
    };
}

impl_span!(
    Constant,
    Field,
    Import,
    Member,
    TagDeclaration,
    TypeDeclaration,
    Variant,
);
