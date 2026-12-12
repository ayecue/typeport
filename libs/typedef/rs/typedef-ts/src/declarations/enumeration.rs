use oxc_ast::ast::Statement;
use oxc_span::SPAN;
use typedef_schema::{Member, TypeDeclaration};

use super::TsDeclarationBuilder;
use crate::ast::EnumMember;
use crate::declarations::metadata::{DOCS, MEMBERS, TAGS};
use crate::runtime::{MEMBER_METADATA_SYMBOL, TAG_SYMBOL};

impl<'t, 'a> TsDeclarationBuilder<'_, 't, 'a> {
    pub(super) fn generate_enumeration(
        &self,
        declaration: &'t TypeDeclaration,
        members: &'t [Member],
    ) -> Vec<Statement<'a>> {
        let ts = self.types.ts();
        let name = &declaration.name;
        let enumeration = ts.create_enumeration(
            ts.attach_docs(&declaration.docs),
            name,
            Member::resolve_values(members)
                .map(|(value, member)| EnumMember {
                    span: ts.attach_docs(&member.docs),
                    name: member.name.clone(),
                    value,
                })
                .collect(),
        );
        let member_tags = ts.create_array_literal(
            Member::resolve_values(members)
                .map(|(value, member)| {
                    let mut properties = vec![
                        ("name", ts.create_string_literal(&member.name)),
                        ("value", ts.create_number_literal(value)),
                    ];

                    properties.extend(
                        self.metadata
                            .generate_docs(&member.docs)
                            .map(|docs| (DOCS, docs)),
                    );
                    properties.push((TAGS, self.metadata.generate_tags(&member.tags)));

                    ts.create_object(properties)
                })
                .collect(),
        );
        let mut namespace: Vec<Statement<'a>> = self
            .codecs
            .iter()
            .flat_map(|codec| codec.generate_enumeration_functions(declaration))
            .collect();

        namespace.extend(self.metadata.generate_docs(&declaration.docs).map(|docs| {
            ts.create_exported_typed_const(SPAN, DOCS, Some(ts.create_string_type()), docs)
        }));
        namespace.extend([
            ts.create_exported_typed_const(
                SPAN,
                TAGS,
                Some(self.metadata.generate_list_type(TAG_SYMBOL)),
                self.metadata.generate_tags(&declaration.tags),
            ),
            ts.create_exported_typed_const(
                SPAN,
                MEMBERS,
                Some(self.metadata.generate_list_type(MEMBER_METADATA_SYMBOL)),
                member_tags,
            ),
        ]);

        vec![enumeration, ts.create_namespace(name, namespace)]
    }
}
