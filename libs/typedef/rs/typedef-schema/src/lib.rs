mod commit;
mod library;
mod migration;
mod versions;

pub use check::{NameCase, NameTable, ReservedName, SchemaCheck};
pub use commit::{
    CURRENT_ENCODING_REVISION, CommitAction, DefinitionHistory, Entry, EntryKind, HISTORY_FOLDER,
    HistoryDefinition, HistoryError, HistoryFileError, HistoryFolder, HistoryForm, ItemMetadata,
    LiteralData, MODEL_NAME, MajorChangelog, MajorData, MajorFooter, OrdinaryTag,
    OrdinaryTagDeclaration, SchemaEntryExtension, SchemaEntryReader, SchemaEntryWriter, TypeCode,
    VersionClassification, VersionDraft, VersionLock, VersionRecord, VersionReplay,
};
pub use error::DefinitionError;
pub use library::SchemaLibrary;
pub use migration::{
    ConversionKind, ConversionMode, Direction, EffectiveField, EffectiveFieldAlignment,
    FieldAlignment, FieldPartition, FillResolution, FillSource, ManualStruct, MigrationQuestion,
    MigrationResponseTable, MigrationSurvey, NumericConversion, PayloadConversion,
    PresenceConversion, PresenceKind, Rename, ResponseSection, Rewrite, Rule, RuleSet, SurveyError,
    TypeConversion, TypeMigration, VersionMigration,
};
pub use model::{
    Constant, DocumentationRef, ExtensionPlace, Field, FieldId, Import, ImportRequirement,
    JSON_NAME_TAG, KEBAB_CASE_TAG, LOWER_CASE_TAG, Length, Literal, LiteralError, Member, MemberId,
    NumberKind, OVERLAY_SUFFIX, OVERLAY_TAG, OverlayChange, Payload, Range, Renamable,
    RequirementTable, Schema, Span, StringEncoding, StringRequirements, TYPEDEF_SCHEMA,
    TYPEDEF_VERSION, Tag, TagDeclaration, TagList, TagPlace, TypeDeclaration, TypeKind, TypeOrigin,
    TypeRef, TypeShape, Value, Variant, VariantId,
};
pub use names::Name;
pub use pattern::{PatternError, PatternTable};
pub use syntax::{FieldHead, SchemaParser, Token, TokenKind};
pub use typedef_schema_definition::{
    ImportResolver, ImportedSchema, check, error, model, names, pattern, syntax,
};
pub use versions::{
    AdditionTable, ComparisonMode, DefinitionVersion, FolderFailure, ImportMinorTable,
    MinorVersionTable, NameFingerprint, SchemaAdditionRecorder, TypeComparison, TypeFingerprint,
    Version, VersionHistory, VersionHistoryError, VersionedDefinition,
};

/// The marker of the runtime contract generated code needs: generated code names it in each runtime crate, package
/// and assembly it uses, so a runtime without it fails to compile or load.
pub const GENERATED_CODE_MARKER: &str = "GENERATED_CODE_0_1";
pub const UTF16_LE_MARKER: &str = "GENERATED_CODE_0_6";
