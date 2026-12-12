use typedef_schema::{Payload, TypeDeclaration, Variant};

use super::CsDeclarationBuilder;
use crate::declarations::metadata::{CsMetadata, NO_FIELDS};
use crate::syntax::code::CsCode;
use crate::syntax::text::{CsText, CsType};

impl<'s> CsDeclarationBuilder<'_, 's> {
    pub(super) fn write_union(
        &self,
        code: &mut CsCode,
        declaration: &'s TypeDeclaration,
        variants: &'s [Variant],
    ) {
        let name = declaration.name.to_pascal_name();

        code.write_docs(declaration.docs.lines());
        code.write_block(format!("public abstract class {name}"), |code| {
            let variant_types: Vec<String> = variants
                .iter()
                .map(|variant| {
                    let variant_name = variant.name.to_pascal_name();
                    let fields = match &variant.payload {
                        Payload::Unit => NO_FIELDS.to_owned(),
                        Payload::Value(ty) => CsMetadata::format_value_field_types(
                            &variant_name,
                            &self.schema.resolve_shape(ty),
                        ),
                        Payload::Fields(fields) => self.metadata.format_field_types(
                            &variant_name,
                            &self.create_properties(&variant_name, fields),
                        ),
                    };

                    format!(
                        "new global::Typeport.Typedef.Core.Tags.VariantType({}, typeof({variant_name}), {}, {fields})",
                        variant.name.to_string_literal(),
                        self.metadata.format_tags(&variant.tags)
                    )
                })
                .collect();

            Self::write_arguments(
                code,
                "public static readonly global::Typeport.Typedef.Core.Tags.UnionType UnionType = new global::Typeport.Typedef.Core.Tags.UnionType(",
                vec![
                    declaration.name.to_string_literal(),
                    self.metadata.format_tags(&declaration.tags),
                    format!("new global::Typeport.Typedef.Core.Tags.VariantType[] {{ {} }}", variant_types.join(", ")),
                ],
            );
            code.write_line("");
            code.write_line(format!("private protected {name}() {{ }}"));

            for variant in variants {
                code.write_line("");
                self.write_variant(code, &name, variant);
            }
        });

        if self.codecs.is_empty() {
            return;
        }

        code.write_line("");
        code.write_block(
            format!(
                "public static class {}",
                declaration.name.to_codec_class_name()
            ),
            |code| {
                for codec in &self.codecs {
                    codec.write_union_members(code, declaration);
                }

                for variant in variants {
                    code.write_line("");
                    code.write_block(
                        format!(
                            "private static class {}",
                            variant.name.to_codec_class_name()
                        ),
                        |code| {
                            for codec in &self.codecs {
                                codec.write_variant_members(code, declaration, variant);
                            }
                        },
                    );
                }
            },
        );
    }

    fn write_variant(&self, code: &mut CsCode, union_name: &str, variant: &'s Variant) {
        let name = variant.name.to_pascal_name();
        let payload_types: Vec<String> = match &variant.payload {
            Payload::Unit => Vec::new(),
            Payload::Value(ty) => vec![self.schema.resolve_shape(ty).to_cs_type()],
            Payload::Fields(fields) => fields
                .iter()
                .map(|field| self.schema.resolve_shape(&field.ty).to_cs_type())
                .collect(),
        };

        assert!(
            !payload_types.iter().any(|ty| ty
                .split(|character: char| !character.is_alphanumeric() && character != '_')
                .any(|part| part == name)),
            "the variant `{name}` of `{union_name}` has the name of a type its payload names, which C# can't refer to \
             inside the variant's class; give one of them another name",
        );

        code.write_docs(variant.docs.lines());
        code.write_block(
            format!("public sealed class {name} : {union_name}"),
            |code| match &variant.payload {
                Payload::Unit => code.write_line(format!("public {name}() {{ }}")),
                Payload::Value(ty) => {
                    let ty = self.schema.resolve_shape(ty).to_cs_type();

                    code.write_block(format!("public {name}({ty} value)"), |code| {
                        code.write_line("Value = value;");
                    });
                    code.write_line("");
                    code.write_line(format!("public {ty} Value {{ get; }}"));
                }
                Payload::Fields(fields) => {
                    Self::write_properties(code, &name, &self.create_properties(&name, fields), 0);
                }
            },
        );
    }
}
