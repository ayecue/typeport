use typedef_schema::{
    AdditionTable, Member, Payload, Schema, TypeDeclaration, TypeKind, TypeShape, Variant,
};

use super::{FieldsPlan, FlagWidth};

#[derive(Debug, Clone, PartialEq)]
pub struct TypePlan<'d> {
    pub declaration: &'d TypeDeclaration,
    pub content: TypeContent<'d>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeContent<'d> {
    Struct(FieldsPlan<'d>),
    Union(Vec<VariantPlan<'d>>),
    Enumeration(Vec<MemberPlan<'d>>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantPlan<'d> {
    pub variant: &'d Variant,
    pub index: u32,
    pub since: u16,
    pub payload: PayloadPlan<'d>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PayloadPlan<'d> {
    Unit,
    Value(TypeShape<'d>),
    Fields(FieldsPlan<'d>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberPlan<'d> {
    pub member: &'d Member,
    pub value: u32,
    pub since: u16,
}

impl<'d> TypePlan<'d> {
    pub(crate) fn new(
        schema: &'d Schema,
        additions: &AdditionTable,
        flag_width: FlagWidth,
        declaration: &'d TypeDeclaration,
    ) -> Self {
        let content = match &declaration.kind {
            TypeKind::Struct { .. } => TypeContent::Struct(FieldsPlan::new(
                schema,
                additions,
                flag_width,
                &schema.resolve_struct_fields(declaration),
            )),
            TypeKind::Union(variants) => TypeContent::Union(
                variants
                    .iter()
                    .map(|variant| VariantPlan {
                        variant,
                        index: variant.index,
                        since: additions.resolve_variant_minor(variant),
                        payload: match &variant.payload {
                            Payload::Unit => PayloadPlan::Unit,
                            Payload::Value(ty) => PayloadPlan::Value(schema.resolve_shape(ty)),
                            Payload::Fields(fields) => {
                                let mut fields: Vec<_> = fields.iter().collect();

                                fields.sort_by_key(|field| field.order);

                                PayloadPlan::Fields(FieldsPlan::new(
                                    schema, additions, flag_width, &fields,
                                ))
                            }
                        },
                    })
                    .collect(),
            ),
            TypeKind::Enumeration(members) => TypeContent::Enumeration(
                Member::resolve_values(members)
                    .map(|(value, member)| MemberPlan {
                        member,
                        value,
                        since: additions.resolve_member_minor(member),
                    })
                    .collect(),
            ),
        };

        Self {
            declaration,
            content,
        }
    }

    #[must_use]
    pub fn name(&self) -> &'d str {
        &self.declaration.name
    }
}
