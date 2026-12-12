mod options;
mod schema;

use duplex_cs::Module;
use duplex_protocol::{Plan, Status};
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
    /// Converts `duplex_cs::Module` assertions into errors.
    fn verify_protocol(module: &ProtocolModule<'_>) -> Result<(), GenerationError> {
        let latest = module.versions.latest();
        let reject = |reason: String| {
            GenerationError::Definition(format!(
                "{} {}: {reason}",
                module.module.name.as_str(),
                latest.version
            ))
        };

        if latest.definition.protocol().is_none() {
            return Err(reject("declares no protocol".to_owned()));
        }

        if *latest.definition.status() == Status::Unavailable {
            return Err(reject("the version is unavailable".to_owned()));
        }

        if latest
            .definition
            .protocol()
            .is_some_and(|protocol| protocol.handshake.is_declared())
        {
            return Err(reject(
                "the protocol has a handshake, which the C# runtime doesn't serve".to_owned(),
            ));
        }

        Plan::new(module.versions)
            .verify_import_minors()
            .map_err(|error| reject(error.to_string()))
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
            roles: vec![Role::Provider],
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
        if module.role != Role::Provider {
            return Err(GenerationError::reject_by_language(
                self.name(),
                "doesn't write the `client` role; its roles are `provider`",
            ));
        }

        Self::verify_protocol(module)?;

        let namespace = options.create_namespace(&module.module.name);
        let imports = CsNamespaceTable::new(
            module
                .imports
                .iter()
                .map(|name| (name.to_snake(), options.create_namespace(name))),
        );
        let source = module.describe();
        let text = Module::generate_provider(module.versions, &namespace, &source)
            .with_imports(&imports)
            .to_string();

        Ok(vec![OutputFile::new(
            options.create_protocol_file_name(module),
            text,
        )])
    }
}
