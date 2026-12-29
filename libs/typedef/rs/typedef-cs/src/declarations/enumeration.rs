use typedef_schema::{Member, TypeDeclaration};

use super::CsDeclarationBuilder;
use crate::syntax::code::CsCode;
use crate::syntax::text::CsText;

impl<'s> CsDeclarationBuilder<'_, 's> {
    pub(super) fn format_metadata_name(declaration: &TypeDeclaration) -> String {
        format!("{}Metadata", declaration.name.to_pascal_name())
    }

    pub(super) fn write_enumeration(
        &self,
        code: &mut CsCode,
        declaration: &'s TypeDeclaration,
        members: &'s [Member],
        codecs: Option<&mut CsCode>,
    ) {
        let name = declaration.name.to_pascal_name();

        code.write_docs(declaration.docs.lines());
        code.write_block(format!("public enum {name} : uint"), |code| {
            for (value, member) in Member::resolve_values(members) {
                code.write_docs(member.docs.lines());
                code.write_line(format!("{} = {value},", member.name.to_pascal_name()));
            }
        });
        code.write_line("");

        let codec_class = format!(
            "public static class {}",
            declaration.name.to_codec_class_name()
        );
        let write_members = |code: &mut CsCode| {
            for codec in &self.codecs {
                codec.write_enumeration_members(code, declaration);
            }
        };

        if let Some(codecs) = codecs {
            let metadata = Self::format_metadata_name(declaration);

            code.write_block(format!("public static class {metadata}"), |code| {
                self.write_enum_metadata(code, declaration, members, true);
            });
            codecs.write_line("");
            codecs.write_block(codec_class, write_members);
        } else {
            code.write_block(codec_class, |code| {
                self.write_enum_metadata(code, declaration, members, false);
                write_members(code);
            });
        }
    }

    fn write_enum_metadata(
        &self,
        code: &mut CsCode,
        declaration: &TypeDeclaration,
        members: &[Member],
        read_only: bool,
    ) {
        let member_types: Vec<String> = Member::resolve_values(members)
            .map(|(value, member)| {
                format!(
                    "new global::Typeport.Typedef.Core.Tags.MemberType({}, {value}u, {})",
                    member.name.to_string_literal(),
                    self.metadata.format_tags(&member.tags)
                )
            })
            .collect();
        let mut members = if member_types.is_empty() {
            "global::System.Array.Empty<global::Typeport.Typedef.Core.Tags.MemberType>()".to_owned()
        } else {
            format!(
                "new global::Typeport.Typedef.Core.Tags.MemberType[] {{ {} }}",
                member_types.join(", ")
            )
        };

        if read_only {
            members = format!("global::System.Array.AsReadOnly({members})");
        }

        Self::write_arguments(
            code,
            "public static readonly global::Typeport.Typedef.Core.Tags.EnumType EnumType = new global::Typeport.Typedef.Core.Tags.EnumType(",
            vec![
                declaration.name.to_string_literal(),
                self.metadata.format_tags(&declaration.tags),
                members,
            ],
        );
    }
}
