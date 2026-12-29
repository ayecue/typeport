use oxc_ast::ast::{ClassElement, Statement};
use oxc_span::SPAN;
use typecast_binary_layout::{BinaryLayout, TypeContent, TypePlan};
use typedef_ts::{ClassMemberModifiers, Parameter, Ts, VALUE_PROPERTY};

use super::{BinaryCodec, BinaryMemberBuilder, BinaryStatementBuilder};
use crate::BinaryLayoutCodec;

const DEFINITION: &str = "definition";

impl<'a> BinaryCodec<'_, 'a> {
    /// Generates standalone binary codecs for a schema of structs and enumerations without imports.
    pub fn generate_standalone(
        ts: &Ts<'a>,
        codec: &dyn BinaryLayoutCodec,
        layout: &BinaryLayout<'_>,
        definition_module: &str,
    ) -> Result<Vec<Statement<'a>>, String> {
        if !layout.schema().imports().is_empty() {
            return Err("standalone binary codecs require a schema without imports".to_owned());
        }

        let builder = BinaryStatementBuilder::new(ts, codec, layout).with_definitions(DEFINITION);
        let binary = BinaryCodec::new(&builder);
        let mut statements = vec![ts.create_namespace_import(DEFINITION, definition_module)];

        statements.extend(builder.requirements().generate_patterns());
        for plan in layout.types() {
            statements.push(binary.generate_standalone_class(plan)?);
        }

        Ok(statements)
    }

    fn generate_standalone_class(&self, plan: &TypePlan<'_>) -> Result<Statement<'a>, String> {
        let name = plan.name();
        let ty = self.codec.types().map_declared_name(name);
        let members = match &plan.content {
            TypeContent::Struct(fields) => {
                self.codec.reset_locals();

                let write = self.codec.write_fields(fields, VALUE_PROPERTY);
                let reader = BinaryMemberBuilder::new(self.codec, fields, ty.clone());

                vec![
                    self.generate_static_write(&ty, write),
                    reader.generate_read(),
                ]
            }
            TypeContent::Enumeration(members) => {
                let (write, read) = self.generate_enumeration_statements(name, members);

                vec![
                    self.generate_static_write(&ty, write),
                    self.ts.create_method(
                        SPAN,
                        "read",
                        vec![self.codec.create_reader_parameter()],
                        self.ts.create_type(&ty, Vec::new()),
                        read,
                        ClassMemberModifiers::STATIC,
                    ),
                ]
            }
            TypeContent::Union(_) => {
                return Err(format!(
                    "standalone binary codecs do not support union `{name}`"
                ));
            }
        };

        Ok(self
            .ts
            .create_class(SPAN, &self.codec.codec_name(name), false, None, members))
    }

    fn generate_static_write(&self, ty: &str, body: Vec<Statement<'a>>) -> ClassElement<'a> {
        self.ts.create_method(
            SPAN,
            "write",
            vec![
                self.codec.create_writer_parameter(),
                Parameter::new(VALUE_PROPERTY, self.ts.create_type(ty, Vec::new())),
            ],
            self.ts.create_void_type(),
            body,
            ClassMemberModifiers::STATIC,
        )
    }
}
