use oxc_ast::ast::Statement;
use typedef_schema::{Field, TypeDeclaration};

use super::{TsDeclarationBuilder, TsFieldMemberBuilder};

impl<'t, 'a> TsDeclarationBuilder<'_, 't, 'a> {
    pub(super) fn generate_structure(
        &self,
        declaration: &'t TypeDeclaration,
        fields: &'t [Field],
    ) -> Vec<Statement<'a>> {
        let ts = self.types.ts();
        let name = &declaration.name;
        let parent = self.schema.find_parent(declaration);
        let mut members = TsFieldMemberBuilder::new(self.types, self.schema, fields, name.clone());

        if let Some(parent) = parent {
            members = members.with_parent(parent);
        }

        let mut elements = self.metadata.generate_static_members(
            &declaration.docs,
            &declaration.tags,
            self.metadata.generate_field_metadata(members.properties()),
            false,
        );

        elements.extend(members.generate_body_members(false));
        elements.extend(members.generate_getters());

        if let Some(original) = declaration
            .overlay
            .as_deref()
            .and_then(|original| self.schema.find_declaration(original))
        {
            elements.push(self.generate_overlay_apply(original));
        }

        for codec in &self.codecs {
            elements.extend(codec.generate_struct_members(declaration));
        }

        let base = parent.map(|parent| {
            (
                ts.create_id(&self.types.map_declared_name(&parent.name)),
                Vec::new(),
            )
        });
        let mut statements = vec![ts.create_class(
            ts.attach_docs(&declaration.docs),
            name,
            false,
            base,
            elements,
        )];
        let interfaces = members.generate_interfaces();

        if !interfaces.is_empty() {
            statements.push(ts.create_namespace(name, interfaces));
        }

        statements
    }
}
