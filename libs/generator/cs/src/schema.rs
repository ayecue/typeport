use typecast_binary_cs::Binary;
use typecast_binary_layout::BinaryLayout;
use typecast_binary_layout_cs::{BinaryCodec, BinaryStatementBuilder};
use typecast_cs::CsRequirementBuilder;
use typecast_json_cs::JsonCodec;
use typecast_termbase_cs::TermbaseCodec;
use typecast_termbase_layout::TermbaseLayout;
use typedef_cs::{CsCode, CsCodec, CsDeclarationBuilder, CsNameTable, CsNamespaceTable};
use typedef_schema::RequirementTable;
use typeport_generator_core::{GenerationError, SchemaModule};

use crate::CsOptions;

pub(crate) struct CsSchemaModule<'m, 'a> {
    pub(crate) module: &'m SchemaModule<'a>,
    pub(crate) options: &'m CsOptions,
}

impl CsSchemaModule<'_, '_> {
    fn create_binary_layout(&self) -> Result<BinaryLayout<'_>, GenerationError> {
        BinaryLayout::at_revision(
            self.module.schema,
            self.module.additions,
            self.module
                .encoding_revision
                .unwrap_or(BinaryLayout::REVISION),
        )
        .map_err(|error| GenerationError::Definition(error.to_string()))
    }

    pub(crate) fn generate_definitions_and_codecs(
        &self,
    ) -> Result<(String, String), GenerationError> {
        let module = self.module;
        let namespace = self.options.create_module_namespace(&module.module);
        let layout = self.create_binary_layout()?;
        let statements = BinaryStatementBuilder::new(&Binary, &layout);
        let binary = BinaryCodec::new(&statements);
        let declarations = CsDeclarationBuilder::new(module.schema).with_codec(&binary);
        let mut names = CsNameTable::for_schema(
            module.schema,
            &namespace,
            true,
            !layout.requirements().patterns().is_empty(),
            std::iter::empty(),
        )
        .map_err(GenerationError::Definition)?;
        let mut definitions = self.create_header(&namespace, &["Typeport.Typedef.Core"])?;
        let mut codecs = self.create_header(&namespace, &["Typeport.Typecast.Binary"])?;

        statements.requirements().generate_patterns(&mut codecs);
        declarations.write_constants(&mut definitions);
        declarations
            .write_types_and_codecs(&mut definitions, &mut codecs, &mut names)
            .map_err(GenerationError::Definition)?;

        Ok((definitions.into_text(), codecs.into_text()))
    }

    pub(crate) fn generate(&self) -> Result<String, GenerationError> {
        let module = self.module;
        let (has_binary, has_json, has_termbase) = (
            module.codecs.contains("binary"),
            module.codecs.contains("json"),
            module.codecs.contains("termbase"),
        );
        let requirement_table = RequirementTable::new(module.schema);
        let layout = has_binary
            .then(|| self.create_binary_layout())
            .transpose()?;
        let binary_statements = layout
            .as_ref()
            .map(|layout| BinaryStatementBuilder::new(&Binary, layout));
        let own_requirements = CsRequirementBuilder::new(&requirement_table);
        let requirements = binary_statements
            .as_ref()
            .map_or(&own_requirements, BinaryStatementBuilder::requirements);
        let binary = binary_statements.as_ref().map(BinaryCodec::new);
        let json = has_json.then(|| JsonCodec::new(module.schema, module.additions, requirements));
        let termbase_layout = has_termbase
            .then(|| TermbaseLayout::new(module.schema, module.additions))
            .transpose()
            .map_err(|error| GenerationError::Definition(error.to_string()))?;
        let termbase = termbase_layout.as_ref().map(TermbaseCodec::new);
        let mut declarations = CsDeclarationBuilder::new(module.schema);

        let namespace = self.options.create_module_namespace(&module.module);

        CsNameTable::for_schema(
            module.schema,
            &namespace,
            has_binary || has_json || has_termbase,
            (has_binary || has_json) && !requirement_table.patterns().is_empty(),
            std::iter::empty(),
        )
        .map_err(GenerationError::Definition)?;

        for codec in [
            binary.as_ref().map(|codec| codec as &dyn CsCodec),
            json.as_ref().map(|codec| codec as &dyn CsCodec),
            termbase.as_ref().map(|codec| codec as &dyn CsCodec),
        ]
        .into_iter()
        .flatten()
        {
            declarations = declarations.with_codec(codec);
        }

        let runtimes: Vec<&str> = [
            (true, "Typeport.Typedef.Core"),
            (has_binary, "Typeport.Typecast.Binary"),
            (has_json, "Typeport.Typecast.Json"),
            (has_termbase, "Typeport.Typecast.Termbase"),
        ]
        .into_iter()
        .filter_map(|(is_selected, namespace)| is_selected.then_some(namespace))
        .collect();
        let mut code = self.create_header(&namespace, &runtimes)?;

        if has_binary || has_json {
            requirements.generate_patterns(&mut code);
        }

        declarations.write_constants(&mut code);
        declarations.write_types(&mut code);

        Ok(code.into_text())
    }

    fn create_header(&self, namespace: &str, runtimes: &[&str]) -> Result<CsCode, GenerationError> {
        let module = self.module;
        let mut code = CsCode::default();

        code.write_line(format!(
            "// Generated by typeport from {}; do not edit.",
            module.source
        ));
        code.write_line("#nullable enable");
        code.write_line("");

        if !module.schema.imports().is_empty() {
            self.create_imports()
                .write_using_directives(&mut code, module.schema)
                .map_err(GenerationError::Definition)?;
            code.write_line("");
        }

        code.write_versioned_runtime_markers(runtimes, |namespace| {
            if namespace == "Typeport.Typecast.Binary" && module.schema.uses_utf16_le() {
                typedef_schema::UTF16_LE_MARKER
            } else {
                typedef_schema::GENERATED_CODE_MARKER
            }
        });
        code.write_line(format!("namespace {namespace};"));
        code.write_line("");

        Ok(code)
    }

    fn create_imports(&self) -> CsNamespaceTable {
        CsNamespaceTable::new(
            self.module
                .imports
                .iter()
                .map(|name| (name.to_snake(), self.options.create_namespace(name))),
        )
    }
}
