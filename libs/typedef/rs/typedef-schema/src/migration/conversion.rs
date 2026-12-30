use super::{ConversionKind, Direction};
use crate::model::{Field, NumberKind, TypeDeclaration};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeConversion<'s> {
    pub direction: Direction,
    pub from: &'s TypeDeclaration,
    pub to: &'s TypeDeclaration,
    pub kind: ConversionKind,
}

impl<'s> TypeConversion<'s> {
    #[must_use]
    pub fn is_automatic(&self) -> bool {
        self.kind == ConversionKind::Automatic
    }

    #[must_use]
    pub fn newer(&self) -> &'s TypeDeclaration {
        if self.direction.is_from_newer() {
            self.from
        } else {
            self.to
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericConversion {
    Identity,
    Widen,
    CheckedNarrow,
}

impl NumericConversion {
    #[must_use]
    pub fn classify(from: NumberKind, to: NumberKind) -> Option<Self> {
        if from == to {
            return Some(Self::Identity);
        }

        let is_widen = matches!(
            (from, to),
            (
                NumberKind::U8,
                NumberKind::U16
                    | NumberKind::U32
                    | NumberKind::U64
                    | NumberKind::I16
                    | NumberKind::I32
                    | NumberKind::I64
                    | NumberKind::Fixed32
                    | NumberKind::Fixed64
            ) | (
                NumberKind::U16,
                NumberKind::U32
                    | NumberKind::U64
                    | NumberKind::I32
                    | NumberKind::I64
                    | NumberKind::Fixed32
                    | NumberKind::Fixed64
            ) | (
                NumberKind::U32,
                NumberKind::U64 | NumberKind::I64 | NumberKind::Fixed32 | NumberKind::Fixed64
            ) | (
                NumberKind::Fixed32,
                NumberKind::U32 | NumberKind::U64 | NumberKind::I64 | NumberKind::Fixed64
            ) | (NumberKind::U64, NumberKind::Fixed64)
                | (NumberKind::Fixed64, NumberKind::U64)
                | (
                    NumberKind::I8,
                    NumberKind::I16 | NumberKind::I32 | NumberKind::I64
                )
                | (NumberKind::I16, NumberKind::I32 | NumberKind::I64)
                | (NumberKind::I32, NumberKind::I64)
                | (NumberKind::F32, NumberKind::F64)
        );

        if is_widen {
            return Some(Self::Widen);
        }

        let both_ints = !matches!(from, NumberKind::F32 | NumberKind::F64)
            && !matches!(to, NumberKind::F32 | NumberKind::F64);

        both_ints.then_some(Self::CheckedNarrow)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceKind {
    Required,
    Optional,
    Nullable,
    OptionalNullable,
}

impl PresenceKind {
    #[must_use]
    pub fn of(field: &Field) -> Self {
        match (field.optional, field.ty.is_nullable()) {
            (false, false) => Self::Required,
            (true, false) => Self::Optional,
            (false, true) => Self::Nullable,
            (true, true) => Self::OptionalNullable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceConversion {
    Same,
    /// `T -> T?`, `T -> optional T`, `T -> optional T?`, `optional T -> optional T?`, `T? -> optional T?`.
    Widen,
    /// `optional T <-> T?`.
    SwapOptionalNullable,
    /// `optional T? -> optional T` or `optional T? -> T?`.
    FlattenOptionalNullable,
    /// `optional/nullable -> required`: uses target fill/default if present, otherwise returns `MigrationError`.
    NarrowToRequired,
}

impl PresenceConversion {
    #[must_use]
    pub fn classify(from: PresenceKind, to: PresenceKind) -> Self {
        if from == to {
            return Self::Same;
        }

        match (from, to) {
            (
                PresenceKind::Required,
                PresenceKind::Optional | PresenceKind::Nullable | PresenceKind::OptionalNullable,
            )
            | (PresenceKind::Optional | PresenceKind::Nullable, PresenceKind::OptionalNullable) => {
                Self::Widen
            }
            (PresenceKind::Optional, PresenceKind::Nullable)
            | (PresenceKind::Nullable, PresenceKind::Optional) => Self::SwapOptionalNullable,
            (PresenceKind::OptionalNullable, PresenceKind::Optional | PresenceKind::Nullable) => {
                Self::FlattenOptionalNullable
            }
            (
                PresenceKind::Optional | PresenceKind::Nullable | PresenceKind::OptionalNullable,
                PresenceKind::Required,
            ) => Self::NarrowToRequired,
            _ => Self::Same,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayloadConversion {
    UnitToUnit,
    ValueToValue,
    FieldsToFields,
    UnitToFields,
    FieldsToUnit,
    ValueToFields { field_name: String },
    FieldsToValue { field_name: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveField<'f> {
    pub field: &'f Field,
    /// Enclosing local `flatten` fields from outermost to innermost.
    pub flatten_path: Vec<&'f Field>,
}

impl<'f> EffectiveField<'f> {
    /// The field that a rule path refers to: the outermost flattened field, or the field itself if not flattened.
    #[must_use]
    pub fn top_field(&self) -> &'f Field {
        self.flatten_path.first().copied().unwrap_or(self.field)
    }
}

/// A flattened field with a `manual field` rule. One migration method returns all its properties.
#[derive(Debug, Clone, PartialEq)]
pub struct ManualStruct<'f> {
    pub field: &'f Field,
    pub declaration: &'f TypeDeclaration,
    pub properties: Vec<&'f Field>,
}

/// Target fields with flattened structs expanded. Fields with a `manual field` rule are in `manual_structs`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldPartition<'f> {
    pub fields: Vec<&'f Field>,
    pub manual_structs: Vec<ManualStruct<'f>>,
}

impl FieldPartition<'_> {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
            && self
                .manual_structs
                .iter()
                .all(|manual_struct| manual_struct.properties.is_empty())
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldAlignment<'f> {
    pub pairs: Vec<(&'f Field, &'f Field)>,
    /// The conversion sets their fill, default or `None`.
    pub target_only: Vec<&'f Field>,
    pub source_only: Vec<&'f Field>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EffectiveFieldAlignment<'f> {
    pub pairs: Vec<(EffectiveField<'f>, EffectiveField<'f>)>,
    pub target_only: Vec<EffectiveField<'f>>,
    pub source_only: Vec<EffectiveField<'f>>,
    /// True if any local `flatten` struct was expanded to align fields.
    pub expanded_flatten: bool,
}
