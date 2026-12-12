use typedef_schema::{AdditionTable, Field, Schema, TypeShape, Value};

use crate::TermbaseLayout;

#[derive(Debug, Clone, PartialEq)]
pub struct FieldPlan<'s> {
    pub field: &'s Field,
    pub ty: TypeShape<'s>,
    pub is_unit_list: bool,
    /// The minor that adds the field: writers of an older minor omit it and readers of one use its fill or
    /// `default`.
    pub since: u16,
    pub default: Option<Value>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldsPlan<'s> {
    fields: Vec<FieldPlan<'s>>,
}

impl<'s> FieldsPlan<'s> {
    pub(crate) fn new(schema: &'s Schema, additions: &AdditionTable, fields: &[&'s Field]) -> Self {
        let mut fields = fields.to_vec();

        fields.sort_by_key(|field| field.order);

        Self {
            fields: fields
                .into_iter()
                .map(|field| FieldPlan {
                    field,
                    ty: schema.resolve_shape(&field.ty),
                    is_unit_list: field.tags.has(TermbaseLayout::UNIT_LIST_TAG),
                    since: additions.resolve_field_minor(field),
                    default: schema.resolve_default(field),
                })
                .collect(),
        }
    }

    pub fn fields(&self) -> impl Iterator<Item = &FieldPlan<'s>> {
        self.fields.iter()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}
