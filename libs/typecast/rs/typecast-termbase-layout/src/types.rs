use typedef_schema::{AdditionTable, Member, Payload, Schema, TypeDeclaration, TypeKind, Variant};

use crate::{FieldsPlan, LayoutError};

#[derive(Debug, Clone, PartialEq)]
pub struct TypePlan<'s> {
    pub declaration: &'s TypeDeclaration,
    pub content: TypeContent<'s>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeContent<'s> {
    Struct(FieldsPlan<'s>),
    Union(Vec<VariantPlan<'s>>),
    Enumeration(Vec<MemberPlan<'s>>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantPlan<'s> {
    pub variant: &'s Variant,
    pub index: u32,
    pub since: u16,
    pub fields: FieldsPlan<'s>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberPlan<'s> {
    pub member: &'s Member,
    pub value: u32,
    pub since: u16,
}

impl<'s> TypePlan<'s> {
    pub(crate) fn new(
        schema: &'s Schema,
        additions: &AdditionTable,
        declaration: &'s TypeDeclaration,
    ) -> Result<Self, LayoutError> {
        let content = match &declaration.kind {
            TypeKind::Struct { .. } => TypeContent::Struct(FieldsPlan::new(
                schema,
                additions,
                &schema.resolve_struct_fields(declaration),
            )),
            TypeKind::Union(variants) => TypeContent::Union(
                variants
                    .iter()
                    .map(|variant| {
                        let fields = match &variant.payload {
                            Payload::Unit => FieldsPlan::default(),
                            Payload::Fields(fields) => FieldsPlan::new(
                                schema,
                                additions,
                                &fields.iter().collect::<Vec<_>>(),
                            ),
                            Payload::Value(_) => {
                                return Err(LayoutError::new(format!(
                                    "the value of variant `{}.{}`; give it fields",
                                    declaration.name, variant.name
                                )));
                            }
                        };

                        Ok(VariantPlan {
                            variant,
                            index: variant.index,
                            since: additions.resolve_variant_minor(variant),
                            fields,
                        })
                    })
                    .collect::<Result<_, _>>()?,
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

        Ok(Self {
            declaration,
            content,
        })
    }

    #[must_use]
    pub fn name(&self) -> &'s str {
        &self.declaration.name
    }
}
