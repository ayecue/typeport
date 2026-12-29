pub(crate) mod member_builder;
mod standalone;
pub(crate) mod statements;

use oxc_ast::ast::{BinaryOperator, ClassElement, Statement};
use oxc_span::SPAN;
use typecast_binary_layout::{
    EnumerationPlan, FieldsPlan, PayloadPlan, TagWidth, TypeContent, TypePlan, VariantPlan,
};
use typedef_schema::{Payload, TypeDeclaration, TypeRef, TypeShape, Variant};
use typedef_ts::{BODY_SYMBOL, ClassMemberModifiers, Parameter, Ts, TsCodec, VALUE_PROPERTY};

use crate::BODY;
use crate::binary::member_builder::BinaryMemberBuilder;
use crate::binary::statements::{BinaryStatementBuilder, Side};

const INDEX: &str = "index";
const ORDINAL: &str = "ordinal";
const RANGE_ERROR: &str = "RangeError";

pub struct BinaryCodec<'t, 'a> {
    ts: &'t Ts<'a>,
    codec: &'t BinaryStatementBuilder<'t, 'a>,
}

impl<'t, 'a> BinaryCodec<'t, 'a> {
    pub fn new(codec: &'t BinaryStatementBuilder<'t, 'a>) -> Self {
        Self {
            ts: codec.ts(),
            codec,
        }
    }

    fn find_plan(&self, declaration: &TypeDeclaration) -> &'t TypePlan<'t> {
        self.codec
            .layout()
            .find_type(&declaration.name)
            .expect("the plan has every declared type")
    }

    fn find_variant_plan(
        &self,
        union: &TypeDeclaration,
        variant: &Variant,
    ) -> (
        &'t typecast_binary_layout::UnionPlan<'t>,
        &'t VariantPlan<'t>,
    ) {
        let TypeContent::Union(union_plan) = &self.find_plan(union).content else {
            unreachable!("`union` is a union");
        };

        let variant_plan = union_plan
            .variants
            .iter()
            .find(|plan| plan.variant.name == variant.name)
            .expect("the plan has every variant");

        (union_plan, variant_plan)
    }

    fn generate_value_variant_members(
        &self,
        class: &str,
        header_statements: Vec<Statement<'a>>,
        shape: &TypeShape<'_>,
        ty: &TypeRef,
    ) -> Vec<ClassElement<'a>> {
        let ts = self.ts;

        self.codec.reset_locals();

        let mut write_statements = header_statements;

        write_statements.push(ts.create_const(
            BODY,
            None,
            ts.create_index(
                ts.create_this(),
                ts.create_id(ts.import_runtime(BODY_SYMBOL)),
            ),
        ));
        write_statements.extend(
            self.codec.wrap_at_import_minor(
                Side::Writer,
                ty,
                self.codec
                    .write_value(shape, &format!("{BODY}.{VALUE_PROPERTY}")),
            ),
        );
        self.codec.reset_locals();

        let mut read_statements = self.codec.wrap_at_import_minor(
            Side::Reader,
            ty,
            self.codec.read_value(shape, VALUE_PROPERTY),
        );

        read_statements.push(ts.create_return(Some(ts.create_new(
            ts.create_path(class),
            vec![ts.create_object(vec![(VALUE_PROPERTY, ts.create_id(VALUE_PROPERTY))])],
        ))));

        vec![
            ts.create_method(
                SPAN,
                "write",
                vec![self.codec.create_writer_parameter()],
                ts.create_void_type(),
                write_statements,
                ClassMemberModifiers::OVERRIDE,
            ),
            ts.create_method(
                SPAN,
                "read",
                vec![self.codec.create_reader_parameter()],
                ts.create_type(class, Vec::new()),
                read_statements,
                ClassMemberModifiers::STATIC,
            ),
        ]
    }
}

impl<'a> TsCodec<'a> for BinaryCodec<'_, 'a> {
    fn generate_struct_members(&self, declaration: &TypeDeclaration) -> Vec<ClassElement<'a>> {
        let TypeContent::Struct(fields) = &self.find_plan(declaration).content else {
            unreachable!("`declaration` is a struct");
        };
        let members = BinaryMemberBuilder::new(self.codec, fields, declaration.name.clone());

        vec![
            members.generate_write(false, Vec::new()),
            members.generate_read(),
        ]
    }

    fn generate_union_members(&self, declaration: &TypeDeclaration) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let name = &declaration.name;
        let TypeContent::Union(union_plan) = &self.find_plan(declaration).content else {
            unreachable!("`declaration` is a union");
        };
        let variants = &union_plan.variants;

        let read_body =
            if union_plan.tag.constant_width() == Some(TagWidth::Zero) && variants.len() == 1 {
                let variant = format!("{name}.{}", variants[0].variant.name);

                vec![ts.create_return(Some(ts.create_method_call(
                    ts.create_path(&variant),
                    "read",
                    vec![ts.create_id("reader")],
                )))]
            } else {
                let cases = variants
                    .iter()
                    .map(|plan| {
                        let variant = format!("{name}.{}", plan.variant.name);
                        let read_call = ts.create_method_call(
                            ts.create_path(&variant),
                            "read",
                            vec![ts.create_id("reader")],
                        );

                        (
                            ts.create_number_literal(plan.index),
                            vec![ts.create_return(Some(read_call))],
                        )
                    })
                    .collect();
                let unknown_throw = ts.create_throw(ts.create_new(
                    ts.create_global(RANGE_ERROR),
                    vec![ts.create_template(
                        &["no variant ", &format!(" of `{name}`")],
                        vec![ts.create_id(INDEX)],
                    )],
                ));

                vec![
                    ts.create_const(INDEX, None, self.codec.create_tag_read(&union_plan.tag)),
                    ts.create_switch(ts.create_id(INDEX), cases, vec![unknown_throw]),
                ]
            };

        vec![
            ts.create_abstract_method(
                "write",
                vec![self.codec.create_writer_parameter()],
                ts.create_void_type(),
            ),
            ts.create_method(
                SPAN,
                "read",
                vec![self.codec.create_reader_parameter()],
                ts.create_type(name, Vec::new()),
                read_body,
                ClassMemberModifiers::STATIC,
            ),
        ]
    }

    fn generate_variant_members(
        &self,
        union: &TypeDeclaration,
        variant: &Variant,
    ) -> Vec<ClassElement<'a>> {
        let ts = self.ts;
        let (union_plan, plan) = self.find_variant_plan(union, variant);
        let class = format!("{}.{}", union.name, variant.name);
        let mut header_statements: Vec<Statement<'a>> = self
            .codec
            .create_version_guard(plan.since)
            .into_iter()
            .collect();

        header_statements.extend(
            self.codec
                .create_tag_write(&union_plan.tag, ts.create_number_literal(plan.index)),
        );

        let empty_plan = FieldsPlan {
            direct_fields: Vec::new(),
            blocks: Vec::new(),
        };
        let fields = match &plan.payload {
            PayloadPlan::Value(shape) => {
                let Payload::Value(ty) = &variant.payload else {
                    unreachable!("a value payload plan is of a value payload");
                };

                return self.generate_value_variant_members(&class, header_statements, shape, ty);
            }
            PayloadPlan::Unit => &empty_plan,
            PayloadPlan::Fields(fields) => fields,
        };
        let members = BinaryMemberBuilder::new(self.codec, fields, class);

        vec![
            members.generate_write(true, header_statements),
            members.generate_read(),
        ]
    }

    fn generate_enumeration_functions(&self, declaration: &TypeDeclaration) -> Vec<Statement<'a>> {
        let ts = self.ts;
        let name = &declaration.name;
        let TypeContent::Enumeration(enumeration) = &self.find_plan(declaration).content else {
            unreachable!("`declaration` is an enumeration");
        };
        let (write, read) = self.generate_enumeration_statements(name, enumeration);

        vec![
            ts.create_exported_function(
                "write",
                vec![
                    self.codec.create_writer_parameter(),
                    Parameter::new(VALUE_PROPERTY, ts.create_type(name, Vec::new())),
                ],
                ts.create_void_type(),
                write,
            ),
            ts.create_exported_function(
                "read",
                vec![self.codec.create_reader_parameter()],
                ts.create_type(name, Vec::new()),
                read,
            ),
        ]
    }
}

impl<'a> BinaryCodec<'_, 'a> {
    fn generate_enumeration_statements(
        &self,
        name: &str,
        enumeration: &EnumerationPlan<'_>,
    ) -> (Vec<Statement<'a>>, Vec<Statement<'a>>) {
        let ts = self.ts;
        let enumeration_name = self.codec.types().map_declared_name(name);
        let members = &enumeration.members;

        if enumeration.tag.constant_width() == Some(TagWidth::Zero) {
            let only = format!("{enumeration_name}.{}", members[0].member.name);

            return (
                Vec::new(),
                vec![ts.create_return(Some(ts.create_path(&only)))],
            );
        }

        let mut write: Vec<Statement<'a>> = members
            .iter()
            .filter_map(|plan| {
                let guard = self.codec.create_version_guard(plan.since)?;

                Some(ts.create_if(
                    ts.create_binary(
                        ts.create_id(VALUE_PROPERTY),
                        BinaryOperator::StrictEquality,
                        ts.create_path(&format!("{enumeration_name}.{}", plan.member.name)),
                    ),
                    vec![guard],
                    None,
                ))
            })
            .collect();

        let unknown_write = ts.create_throw(ts.create_new(
            ts.create_global(RANGE_ERROR),
            vec![ts.create_template(
                &["no member ", &format!(" of `{name}`")],
                vec![ts.create_id(VALUE_PROPERTY)],
            )],
        ));

        if enumeration.is_positional() {
            write.extend(
                self.codec
                    .create_tag_write(&enumeration.tag, ts.create_id(VALUE_PROPERTY)),
            );
        } else {
            let cases = members
                .iter()
                .map(|plan| {
                    let mut stmts = self
                        .codec
                        .create_tag_write(&enumeration.tag, ts.create_number_literal(plan.ordinal));

                    stmts.push(ts.create_return(None));

                    (
                        ts.create_path(&format!("{enumeration_name}.{}", plan.member.name)),
                        stmts,
                    )
                })
                .collect();

            write.push(ts.create_switch(ts.create_id(VALUE_PROPERTY), cases, vec![unknown_write]));
        }

        let count =
            u32::try_from(members.len()).expect("an enumeration has fewer than 2^32 members");
        let unknown_read = ts.create_throw(ts.create_new(
            ts.create_global(RANGE_ERROR),
            vec![ts.create_template(
                &["no member ", &format!(" of `{name}`")],
                vec![ts.create_id(ORDINAL)],
            )],
        ));

        let read = if enumeration.is_positional() {
            vec![
                ts.create_const(ORDINAL, None, self.codec.create_tag_read(&enumeration.tag)),
                ts.create_if(
                    ts.create_binary(
                        ts.create_id(ORDINAL),
                        BinaryOperator::GreaterEqualThan,
                        ts.create_number_literal(count),
                    ),
                    vec![unknown_read],
                    None,
                ),
                ts.create_return(Some(ts.create_id(ORDINAL))),
            ]
        } else {
            let cases = members
                .iter()
                .map(|plan| {
                    (
                        ts.create_number_literal(plan.ordinal),
                        vec![ts.create_return(Some(
                            ts.create_path(&format!("{enumeration_name}.{}", plan.member.name)),
                        ))],
                    )
                })
                .collect();

            vec![
                ts.create_const(ORDINAL, None, self.codec.create_tag_read(&enumeration.tag)),
                ts.create_switch(ts.create_id(ORDINAL), cases, vec![unknown_read]),
            ]
        };

        (write, read)
    }
}
