use typedef_schema::{
    AdditionTable, Member, Payload, Schema, TypeDeclaration, TypeKind, TypeShape, Variant,
};

use super::{FieldsPlan, FlagWidth, TagPlan};

#[derive(Debug, Clone, PartialEq)]
pub struct TypePlan<'d> {
    pub declaration: &'d TypeDeclaration,
    pub content: TypeContent<'d>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeContent<'d> {
    Struct(FieldsPlan<'d>),
    Union(UnionPlan<'d>),
    Enumeration(EnumerationPlan<'d>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnionPlan<'d> {
    pub tag: TagPlan,
    pub variants: Vec<VariantPlan<'d>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumerationPlan<'d> {
    pub tag: TagPlan,
    pub members: Vec<MemberPlan<'d>>,
}

impl EnumerationPlan<'_> {
    /// Whether every member's schema value equals its dense 0-based wire ordinal.
    #[must_use]
    pub fn is_positional(&self) -> bool {
        self.members
            .iter()
            .all(|member| member.value == member.ordinal)
    }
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
    /// Dense 0-based wire ordinal (`0, 1, 2, ...`).
    pub ordinal: u32,
    /// Explicit or positional schema value.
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
            TypeKind::Union(variants) => {
                let plans: Vec<VariantPlan<'d>> = variants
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
                    .collect();
                let tag = TagPlan::from_minors(plans.iter().map(|variant| variant.since));

                TypeContent::Union(UnionPlan {
                    tag,
                    variants: plans,
                })
            }
            TypeKind::Enumeration(members) => {
                let plans: Vec<MemberPlan<'d>> = Member::resolve_values(members)
                    .enumerate()
                    .map(|(ordinal, (value, member))| MemberPlan {
                        member,
                        ordinal: u32::try_from(ordinal)
                            .expect("an enumeration has fewer than 2^32 members"),
                        value,
                        since: additions.resolve_member_minor(member),
                    })
                    .collect();
                let tag = TagPlan::from_minors(plans.iter().map(|member| member.since));

                TypeContent::Enumeration(EnumerationPlan {
                    tag,
                    members: plans,
                })
            }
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
