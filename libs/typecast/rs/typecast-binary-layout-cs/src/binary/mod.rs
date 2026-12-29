pub(crate) mod statements;

use typecast_binary_layout::{
    PayloadPlan, TagPlan, TagWidth, TagWidthTransition, TypeContent, TypePlan, UnionPlan,
    VariantPlan,
};
use typedef_cs::{CsCode, CsCodec, CsText};
use typedef_schema::{Payload, TypeDeclaration, TypeRef, Variant};

use crate::binary::statements::BinaryStatementBuilder;

pub struct BinaryCodec<'p, 'd> {
    codec: &'p BinaryStatementBuilder<'p, 'd>,
}

impl<'p, 'd> BinaryCodec<'p, 'd> {
    pub fn new(codec: &'p BinaryStatementBuilder<'p, 'd>) -> Self {
        Self { codec }
    }

    fn find_plan(&self, declaration: &TypeDeclaration) -> &'p TypePlan<'d> {
        self.codec
            .layout()
            .find_type(&declaration.name)
            .expect("the plan has every declared type")
    }

    fn find_variant_plan(
        &self,
        union: &TypeDeclaration,
        variant: &Variant,
    ) -> (&'p UnionPlan<'d>, &'p VariantPlan<'d>) {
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

    fn payload_type(variant: &Variant) -> &TypeRef {
        let Payload::Value(ty) = &variant.payload else {
            unreachable!("a value payload plan is of a value payload");
        };

        ty
    }

    fn write_version_guard(&self, code: &mut CsCode, since: u16) {
        if since > 0 {
            let errors = self.codec.codec().error_path();

            code.write_block(format!("if (writer.Minor < {since})"), |code| {
                code.write_line(format!(
                    "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.Unavailable);"
                ));
            });
        }
    }

    fn write_tag(code: &mut CsCode, tag: &TagPlan, ordinal_expr: &str) {
        if let Some(width) = tag.constant_width() {
            Self::write_tag_width(code, width, ordinal_expr);

            return;
        }

        Self::write_tag_chain(code, &tag.widths, ordinal_expr);
    }

    fn write_tag_chain(code: &mut CsCode, transitions: &[TagWidthTransition], ordinal_expr: &str) {
        let (first, rest) = transitions
            .split_first()
            .expect("TagPlan has at least one transition");

        if rest.is_empty() {
            Self::write_tag_width(code, first.width, ordinal_expr);

            return;
        }

        let next_since = rest[0].since;

        code.write_block(format!("if (writer.Minor < {next_since})"), |code| {
            Self::write_tag_width(code, first.width, ordinal_expr);
        });
        code.write_block("else", |code| {
            Self::write_tag_chain(code, rest, ordinal_expr);
        });
    }

    fn write_tag_width(code: &mut CsCode, width: TagWidth, ordinal_expr: &str) {
        match width {
            TagWidth::Zero => {}
            TagWidth::U8 => code.write_line(format!("writer.WriteU8((byte)({ordinal_expr}));")),
            TagWidth::U16 => {
                code.write_line(format!("writer.WriteFixed16((ushort)({ordinal_expr}));"));
            }
            TagWidth::U32 => {
                code.write_line(format!("writer.WriteFixed32((uint)({ordinal_expr}));"));
            }
        }
    }

    fn read_tag_expression(tag: &TagPlan) -> String {
        if let Some(width) = tag.constant_width() {
            return Self::read_tag_width(width).to_owned();
        }

        Self::read_tag_chain(&tag.widths)
    }

    fn read_tag_chain(transitions: &[TagWidthTransition]) -> String {
        let (first, rest) = transitions
            .split_first()
            .expect("TagPlan has at least one transition");
        let lower = Self::read_tag_width(first.width);

        if rest.is_empty() {
            return lower.to_owned();
        }

        let next_since = rest[0].since;
        let upper = Self::read_tag_chain(rest);

        format!("(reader.Minor < {next_since} ? {lower} : {upper})")
    }

    fn read_tag_width(width: TagWidth) -> &'static str {
        match width {
            TagWidth::Zero => "0u",
            TagWidth::U8 => "(uint)reader.ReadU8()",
            TagWidth::U16 => "(uint)reader.ReadFixed16()",
            TagWidth::U32 => "reader.ReadFixed32()",
        }
    }
}

impl CsCodec for BinaryCodec<'_, '_> {
    fn write_struct_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let TypeContent::Struct(fields) = &self.find_plan(declaration).content else {
            unreachable!("`declaration` is a struct");
        };
        let name = declaration.name.to_pascal_name();
        let owner = self.codec.create_owner(name.clone(), fields);
        let writer_parameter = self.codec.codec().writer_parameter();
        let reader_parameter = self.codec.codec().reader_parameter();

        code.write_line("");
        code.write_block(
            format!("public static void Write({writer_parameter}, {name} value)"),
            |code| {
                self.codec.reset_locals();
                self.codec.write_fields(code, fields, &owner, "value");
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({reader_parameter})"),
            |code| {
                self.codec.reset_locals();

                let locals = self.codec.read_fields(code, fields, &owner);

                code.write_line(format!("return new {name}({});", locals.join(", ")));
            },
        );
    }

    fn write_union_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let TypeContent::Union(union_plan) = &self.find_plan(declaration).content else {
            unreachable!("`declaration` is a union");
        };
        let variants = &union_plan.variants;
        let name = declaration.name.to_pascal_name();
        let writer_parameter = self.codec.codec().writer_parameter();
        let reader_parameter = self.codec.codec().reader_parameter();
        let errors = self.codec.codec().error_path();

        code.write_line("");
        code.write_block(
            format!("public static void Write({writer_parameter}, {name} value)"),
            |code| {
                code.write_block("switch (value)", |code| {
                    for variant in variants {
                        code.write_line(format!(
                            "case {name}.{} variant: {}.Write(writer, variant); return;",
                            variant.variant.name.to_pascal_name(),
                            variant.variant.name.to_codec_class_name()
                        ));
                    }

                    code.write_line(
                        "default: throw new global::System.ArgumentNullException(nameof(value));",
                    );
                });
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({reader_parameter})"),
            |code| {
                if union_plan.tag.constant_width() == Some(TagWidth::Zero) && variants.len() == 1 {
                    code.write_line(format!(
                        "return {}.Read(reader);",
                        variants[0].variant.name.to_codec_class_name()
                    ));

                    return;
                }

                let tag_read = Self::read_tag_expression(&union_plan.tag);

                code.write_line(format!("var index = {tag_read};"));
                code.write_block("switch (index)", |code| {
                    for variant in variants {
                        code.write_line(format!(
                            "case {}: return {}.Read(reader);",
                            variant.index,
                            variant.variant.name.to_codec_class_name()
                        ));
                    }

                    code.write_line(format!(
                        "default: throw new global::{errors}.DecodeException($\"no variant {{index}} of `{name}`\");"
                    ));
                });
            },
        );
    }

    fn write_variant_members(&self, code: &mut CsCode, union: &TypeDeclaration, variant: &Variant) {
        let (union_plan, plan) = self.find_variant_plan(union, variant);
        let variant_name = variant.name.to_pascal_name();
        let name = format!("{}.{variant_name}", union.name.to_pascal_name());
        let writer_parameter = self.codec.codec().writer_parameter();
        let reader_parameter = self.codec.codec().reader_parameter();

        code.write_line("");
        code.write_block(
            format!("public static void Write({writer_parameter}, {name} value)"),
            |code| {
                self.codec.reset_locals();
                self.write_version_guard(code, plan.since);
                Self::write_tag(code, &union_plan.tag, &format!("{}u", plan.index));

                match &plan.payload {
                    PayloadPlan::Unit => {}
                    PayloadPlan::Value(shape) => {
                        self.codec.write_at_import_minor(
                            code,
                            "writer",
                            Self::payload_type(variant),
                            |code| self.codec.write_value(code, shape, "value.Value"),
                        );
                    }
                    PayloadPlan::Fields(fields) => {
                        let owner = self.codec.create_owner(variant_name.clone(), fields);

                        self.codec.write_fields(code, fields, &owner, "value");
                    }
                }
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({reader_parameter})"),
            |code| {
                self.codec.reset_locals();

                match &plan.payload {
                    PayloadPlan::Unit => code.write_line(format!("return new {name}();")),
                    PayloadPlan::Value(shape) => {
                        self.codec.write_at_import_minor(
                            code,
                            "reader",
                            Self::payload_type(variant),
                            |code| self.codec.read_value(code, shape, "value"),
                        );
                        code.write_line(format!("return new {name}(value);"));
                    }
                    PayloadPlan::Fields(fields) => {
                        let owner = self.codec.create_owner(variant_name.clone(), fields);
                        let locals = self.codec.read_fields(code, fields, &owner);

                        code.write_line(format!("return new {name}({});", locals.join(", ")));
                    }
                }
            },
        );
    }

    fn write_enumeration_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        let TypeContent::Enumeration(enumeration) = &self.find_plan(declaration).content else {
            unreachable!("`declaration` is an enumeration");
        };
        let members = &enumeration.members;
        let name = declaration.name.to_pascal_name();
        let writer_parameter = self.codec.codec().writer_parameter();
        let reader_parameter = self.codec.codec().reader_parameter();
        let errors = self.codec.codec().error_path();

        if enumeration.tag.constant_width() == Some(TagWidth::Zero) {
            let only = members[0].member.name.to_pascal_name();

            code.write_line("");
            code.write_block(
                format!("public static void Write({writer_parameter}, {name} value)"),
                |_| {},
            );
            code.write_line("");
            code.write_block(
                format!("public static {name} Read({reader_parameter})"),
                |code| {
                    code.write_line(format!("return {name}.{only};"));
                },
            );

            return;
        }

        code.write_line("");
        code.write_block(
            format!("public static void Write({writer_parameter}, {name} value)"),
            |code| {
                for member in members.iter().filter(|member| member.since > 0) {
                    code.write_block(
                        format!(
                            "if (value == {name}.{} && writer.Minor < {})",
                            member.member.name.to_pascal_name(),
                            member.since
                        ),
                        |code| {
                            code.write_line(format!(
                                "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.Unavailable);"
                            ));
                        },
                    );
                }

                if enumeration.is_positional() {
                    Self::write_tag(code, &enumeration.tag, "(uint)value");
                } else {
                    let cases = members
                        .iter()
                        .map(|member| {
                            format!(
                                "{name}.{} => {}u",
                                member.member.name.to_pascal_name(),
                                member.ordinal
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");

                    code.write_line(format!(
                        "uint ordinal = value switch {{ {cases}, _ => throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange) }};"
                    ));
                    Self::write_tag(code, &enumeration.tag, "ordinal");
                }
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({reader_parameter})"),
            |code| {
                let tag_read = Self::read_tag_expression(&enumeration.tag);

                code.write_line(format!("var ordinal = {tag_read};"));

                if enumeration.is_positional() {
                    code.write_block(format!("if (ordinal >= {}u)", members.len()), |code| {
                        code.write_line(format!(
                            "throw new global::{errors}.DecodeException($\"no member {{ordinal}} of `{name}`\");"
                        ));
                    });
                    code.write_line(format!("return ({name})ordinal;"));
                } else {
                    code.write_block("switch (ordinal)", |code| {
                        for member in members {
                            code.write_line(format!(
                                "case {}u: return {name}.{};",
                                member.ordinal,
                                member.member.name.to_pascal_name()
                            ));
                        }

                        code.write_line(format!(
                            "default: throw new global::{errors}.DecodeException($\"no member {{ordinal}} of `{name}`\");"
                        ));
                    });
                }
            },
        );
    }
}
