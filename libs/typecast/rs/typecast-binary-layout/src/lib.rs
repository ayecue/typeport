mod encoding;
mod fields;
mod types;

use std::collections::HashMap;

pub use encoding::{
    IntEncoding, LengthEncoding, ListEncoding, TagPlan, TagWidth, TagWidthTransition,
};
pub use fields::{
    Bit, BitField, BlockPlan, FieldPlan, FieldValue, FieldsPlan, FixedField, FlagWidth,
    FlattenSegment, Presence,
};
use typedef_schema::{AdditionTable, Field, RequirementTable, Schema, TypeRef};
pub use types::{
    EnumerationPlan, MemberPlan, PayloadPlan, TypeContent, TypePlan, UnionPlan, VariantPlan,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodingRevisionError {
    pub revision: u32,
}

impl std::fmt::Display for EncodingRevisionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "binary encoding revision {} is not supported; only revision {} is available",
            self.revision,
            BinaryLayout::REVISION
        )
    }
}

impl std::error::Error for EncodingRevisionError {}

#[derive(Debug, Clone, PartialEq)]
pub struct BinaryLayout<'s> {
    schema: &'s Schema,
    additions: &'s AdditionTable,
    flag_width: FlagWidth,
    types: Vec<TypePlan<'s>>,
    type_index: HashMap<&'s str, usize>,
    requirements: RequirementTable<'s>,
    uses_utf16_le: bool,
}

impl<'s> BinaryLayout<'s> {
    pub const REVISION: u32 = 1;

    #[must_use]
    pub fn new(schema: &'s Schema, additions: &'s AdditionTable) -> Self {
        Self::at_revision(schema, additions, Self::REVISION).expect("revision 1 is supported")
    }

    pub fn at_revision(
        schema: &'s Schema,
        additions: &'s AdditionTable,
        revision: u32,
    ) -> Result<Self, EncodingRevisionError> {
        Self::with_flag_width(schema, additions, revision, FlagWidth::BYTE)
    }

    pub fn with_flag_width(
        schema: &'s Schema,
        additions: &'s AdditionTable,
        revision: u32,
        flag_width: FlagWidth,
    ) -> Result<Self, EncodingRevisionError> {
        if revision != Self::REVISION {
            return Err(EncodingRevisionError { revision });
        }

        let types: Vec<_> = schema
            .types()
            .iter()
            .map(|declaration| TypePlan::new(schema, additions, flag_width, declaration))
            .collect();
        let type_index = types
            .iter()
            .enumerate()
            .map(|(index, plan)| (plan.name(), index))
            .collect();

        Ok(Self {
            schema,
            additions,
            flag_width,
            types,
            type_index,
            requirements: RequirementTable::new(schema),
            uses_utf16_le: schema.uses_utf16_le(),
        })
    }

    #[must_use]
    pub fn schema(&self) -> &'s Schema {
        self.schema
    }

    #[must_use]
    pub fn additions(&self) -> &'s AdditionTable {
        self.additions
    }

    #[must_use]
    pub fn flag_width(&self) -> FlagWidth {
        self.flag_width
    }

    #[must_use]
    pub fn types(&self) -> &[TypePlan<'s>] {
        &self.types
    }

    #[must_use]
    pub fn find_type(&self, name: &str) -> Option<&TypePlan<'s>> {
        self.type_index.get(name).map(|&index| &self.types[index])
    }

    #[must_use]
    pub fn requirements(&self) -> &RequirementTable<'s> {
        &self.requirements
    }

    /// Sorts the supplied fields by `Field::order` before planning their encoding.
    #[must_use]
    pub fn plan_fields(&self, fields: &[&'s Field]) -> FieldsPlan<'s> {
        let mut fields = fields.to_vec();

        fields.sort_by_key(|field| field.order);

        FieldsPlan::new(self.schema, self.additions, self.flag_width, &fields)
    }

    #[must_use]
    pub fn uses_utf16_le(&self) -> bool {
        self.uses_utf16_le
    }

    /// For a payload encoded outside the schema's declared types.
    pub fn add_payload(&mut self, ty: &'s TypeRef) {
        self.uses_utf16_le |= ty.uses_utf16_le();
        self.add_patterns_of(ty);
    }

    pub fn add_patterns_of(&mut self, ty: &'s TypeRef) {
        self.requirements.add_patterns_of(ty);
    }
}
