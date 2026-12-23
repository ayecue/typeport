pub mod check;
pub mod error;
pub mod imports;
pub mod migration;
pub mod model;
pub mod syntax;
pub mod version;

/// Declaration-name casing at the facade's original module path.
pub mod names {
    pub use crate::model::Name;
}

/// Pattern validation at the facade's original module path.
pub mod pattern {
    pub use crate::model::{PatternError, PatternTable};
}

pub use check::{NameCase, NameTable, ReservedName, SchemaCheck};
pub use error::DefinitionError;
pub use imports::{ImportResolver, ImportedSchema};
pub use migration::{
    ConversionKind, ConversionMode, Direction, EntryKind, FillSource, Rename, Rewrite, Rule,
    RuleSet, VersionMigration,
};
pub use model::{
    Constant, DocumentationRef, ExtensionPlace, Field, FieldId, Import, ImportRequirement,
    JSON_NAME_TAG, KEBAB_CASE_TAG, LOWER_CASE_TAG, Length, Literal, LiteralError, Member, MemberId,
    NumberKind, OVERLAY_SUFFIX, OVERLAY_TAG, OverlayChange, Payload, Range, Renamable,
    RequirementTable, Schema, SchemaBuilder, Span, StringEncoding, StringRequirements,
    TYPEDEF_SCHEMA, TYPEDEF_VERSION, Tag, TagDeclaration, TagList, TagPlace, TypeDeclaration,
    TypeKind, TypeOrigin, TypeRef, TypeShape, Value, Variant, VariantId,
};
pub use names::Name;
pub use pattern::{PatternError, PatternTable};
pub use syntax::{FieldHead, SchemaParser, Token, TokenKind};
pub use version::{AdditionTable, Version};
