pub(crate) mod statements;

use typecast_binary_layout::{PayloadPlan, TypeContent, TypePlan, VariantPlan};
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

    fn find_variant_plan(&self, union: &TypeDeclaration, variant: &Variant) -> &'p VariantPlan<'d> {
        let TypeContent::Union(variants) = &self.find_plan(union).content else {
            unreachable!("`union` is a union");
        };

        variants
            .iter()
            .find(|plan| plan.variant.name == variant.name)
            .expect("the plan has every variant")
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
        let TypeContent::Union(variants) = &self.find_plan(declaration).content else {
            unreachable!("`declaration` is a union");
        };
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
                code.write_line("var index = reader.ReadU32();");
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
        let plan = self.find_variant_plan(union, variant);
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
                code.write_line(format!("writer.WriteU32({});", plan.index));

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
        let TypeContent::Enumeration(members) = &self.find_plan(declaration).content else {
            unreachable!("`declaration` is an enumeration");
        };
        let name = declaration.name.to_pascal_name();
        let writer_parameter = self.codec.codec().writer_parameter();
        let reader_parameter = self.codec.codec().reader_parameter();
        let errors = self.codec.codec().error_path();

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

                code.write_line("writer.WriteU32((uint)value);");
            },
        );
        code.write_line("");
        code.write_block(
            format!("public static {name} Read({reader_parameter})"),
            |code| {
                code.write_line("var value = reader.ReadU32();");
                code.write_block("switch (value)", |code| {
                    let cases: Vec<String> = members
                        .iter()
                        .map(|member| format!("case {}:", member.value))
                        .collect();

                    code.write_line(format!("{} return ({name})value;", cases.join(" ")));
                    code.write_line(format!(
                        "default: throw new global::{errors}.DecodeException($\"no member {{value}} of `{name}`\");"
                    ));
                });
            },
        );
    }
}
