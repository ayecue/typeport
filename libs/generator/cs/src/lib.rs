mod options;
mod schema;

use duplex_cs::Module;
use typedef_cs::CsNamespaceTable;
use typeport_generator_core::{
    DefinitionGenerator, GenerationError, ModuleName, OutputFile, ProtocolModule, Role,
    SchemaModule, Support,
};

pub use crate::options::CsOptions;
use crate::schema::CsSchemaModule;

#[derive(Debug, Clone, Copy, Default)]
pub struct CsGenerator;

impl CsGenerator {
    /// Generates type definitions and binary codecs into separate assemblies.
    pub fn generate_definitions_and_codecs(
        &self,
        module: &SchemaModule<'_>,
        options: &CsOptions,
        codec_file: &str,
    ) -> Result<(OutputFile, OutputFile), GenerationError> {
        let (definitions, codecs) =
            CsSchemaModule { module, options }.generate_definitions_and_codecs()?;

        Ok((
            OutputFile::new(self.name_file(&module.module, options), definitions),
            OutputFile::new(codec_file, codecs),
        ))
    }
}

impl DefinitionGenerator for CsGenerator {
    type Options = CsOptions;

    fn name(&self) -> &'static str {
        "cs"
    }

    fn describe_support(&self) -> Support {
        Support {
            codecs: vec!["binary", "json", "termbase"],
            roles: vec![Role::Client, Role::Provider],
            migrations: false,
        }
    }

    fn name_file(&self, module: &ModuleName, options: &CsOptions) -> String {
        options.create_file_name(module)
    }

    fn generate_schema(
        &self,
        module: &SchemaModule<'_>,
        options: &CsOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(vec![OutputFile::new(
            self.name_file(&module.module, options),
            CsSchemaModule { module, options }.generate()?,
        )])
    }

    fn generate_protocol(
        &self,
        module: &ProtocolModule<'_>,
        options: &CsOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let namespace = options.create_namespace(&module.module.name);
        let imports = CsNamespaceTable::new(
            module
                .imports
                .iter()
                .map(|name| (name.to_snake(), options.create_namespace(name))),
        );
        let source = module.describe();
        let text = Module::generate_with_imports(
            module.versions,
            module.role,
            &namespace,
            &source,
            &imports,
        )
        .map_err(|reason| {
            GenerationError::Definition(format!(
                "{} {}: {reason}",
                module.module.name.as_str(),
                module.versions.latest().version
            ))
        })?
        .to_string();

        Ok(vec![OutputFile::new(
            options.create_protocol_file_name(module),
            text,
        )])
    }
}
