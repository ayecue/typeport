use super::{ConversionKind, Direction};
use crate::model::{Field, TypeDeclaration};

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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldAlignment<'f> {
    pub pairs: Vec<(&'f Field, &'f Field)>,
    /// The conversion sets their fill, default or `None`.
    pub target_only: Vec<&'f Field>,
    pub source_only: Vec<&'f Field>,
}
