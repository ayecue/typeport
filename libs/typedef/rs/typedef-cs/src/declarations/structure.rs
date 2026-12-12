use typedef_schema::{Field, TypeDeclaration};

use super::CsDeclarationBuilder;
use crate::declarations::metadata::CsMetadata;
use crate::syntax::code::CsCode;
use crate::syntax::text::CsText;

impl<'s> CsDeclarationBuilder<'_, 's> {
    pub(super) fn write_structure(
        &self,
        code: &mut CsCode,
        declaration: &'s TypeDeclaration,
        fields: &'s [Field],
    ) {
        let name = declaration.name.to_pascal_name();
        let properties = self.create_struct_properties(declaration);
        let base_property_count = properties.len() - self.schema.flatten_fields(fields).len();
        let parent = self.schema.find_parent(declaration);
        let modifier = if self.schema.has_extensions(declaration) {
            "public"
        } else {
            "public sealed"
        };
        let head = match parent {
            Some(parent) => format!("{modifier} class {name} : {}", parent.name.to_pascal_name()),
            None => format!("{modifier} class {name}"),
        };
        let struct_type = if parent.is_some() {
            "public static new readonly global::Typeport.Typedef.Core.Tags.StructType StructType = new global::Typeport.Typedef.Core.Tags.StructType("
        } else {
            "public static readonly global::Typeport.Typedef.Core.Tags.StructType StructType = new global::Typeport.Typedef.Core.Tags.StructType("
        };

        code.write_docs(declaration.docs.lines());
        code.write_block(head, |code| {
            Self::write_arguments(
                code,
                struct_type,
                vec![
                    declaration.name.to_string_literal(),
                    self.metadata.format_tags(&declaration.tags),
                    self.metadata.format_field_types(&name, &properties),
                    CsMetadata::format_create(&name, &properties),
                ],
            );
            code.write_line("");
            Self::write_properties(code, &name, &properties, base_property_count);

            if let Some(original) = declaration
                .overlay
                .as_deref()
                .and_then(|original| self.schema.find_declaration(original))
            {
                self.write_overlay_apply(code, declaration, original);
            }
        });

        if !self.codecs.is_empty() {
            code.write_line("");
            code.write_block(
                format!(
                    "public static class {}",
                    declaration.name.to_codec_class_name()
                ),
                |code| {
                    for codec in &self.codecs {
                        codec.write_struct_members(code, declaration);
                    }
                },
            );
        }
    }
}
