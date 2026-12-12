use typedef_schema::{Member, TypeDeclaration};

use super::CsDeclarationBuilder;
use crate::syntax::code::CsCode;
use crate::syntax::text::CsText;

impl<'s> CsDeclarationBuilder<'_, 's> {
    pub(super) fn write_enumeration(
        &self,
        code: &mut CsCode,
        declaration: &'s TypeDeclaration,
        members: &'s [Member],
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
        code.write_block(
            format!(
                "public static class {}",
                declaration.name.to_codec_class_name()
            ),
            |code| {
                let member_types: Vec<String> = Member::resolve_values(members)
                    .map(|(value, member)| {
                        format!(
                            "new global::Typeport.Typedef.Core.Tags.MemberType({}, {value}u, {})",
                            member.name.to_string_literal(),
                            self.metadata.format_tags(&member.tags)
                        )
                    })
                    .collect();

                Self::write_arguments(
                    code,
                    "public static readonly global::Typeport.Typedef.Core.Tags.EnumType EnumType = new global::Typeport.Typedef.Core.Tags.EnumType(",
                    vec![
                        declaration.name.to_string_literal(),
                        self.metadata.format_tags(&declaration.tags),
                        if member_types.is_empty() {
                            "global::System.Array.Empty<global::Typeport.Typedef.Core.Tags.MemberType>()".to_owned()
                        } else {
                            format!(
                                "new global::Typeport.Typedef.Core.Tags.MemberType[] {{ {} }}",
                                member_types.join(", ")
                            )
                        },
                    ],
                );

                for codec in &self.codecs {
                    codec.write_enumeration_members(code, declaration);
                }
            },
        );
    }
}
