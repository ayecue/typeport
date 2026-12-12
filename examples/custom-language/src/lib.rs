use serde::Deserialize;
use typeport_generator_core::{
    DefinitionGenerator, GenerationError, ModuleName, OutputFile, ProtocolModule, Role,
    SchemaModule, Support,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SummaryOptions {
    pub heading: String,
}

impl Default for SummaryOptions {
    fn default() -> Self {
        Self {
            heading: "Summary of".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SummaryGenerator;

impl DefinitionGenerator for SummaryGenerator {
    type Options = SummaryOptions;

    fn name(&self) -> &'static str {
        "summary"
    }

    fn describe_support(&self) -> Support {
        Support {
            codecs: Vec::new(),
            roles: vec![Role::Client, Role::Provider],
            migrations: false,
        }
    }

    fn name_file(&self, module: &ModuleName, _options: &SummaryOptions) -> String {
        format!("{}.txt", module.name.as_str())
    }

    fn generate_schema(
        &self,
        module: &SchemaModule<'_>,
        options: &SummaryOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let mut summary = vec![format!("{} {}", options.heading, module.source)];

        summary.extend(
            module
                .imports
                .iter()
                .map(|name| format!("import {}", name.as_str())),
        );
        summary.extend(
            module
                .schema
                .types()
                .iter()
                .filter(|declaration| declaration.origin.is_none())
                .map(|declaration| format!("type {}", declaration.name)),
        );

        Ok(vec![OutputFile::new(
            self.name_file(&module.module, options),
            summary.join("\n") + "\n",
        )])
    }

    fn generate_protocol(
        &self,
        module: &ProtocolModule<'_>,
        options: &SummaryOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let definition = &module.versions.latest().definition;
        let protocol = definition.protocol().ok_or_else(|| {
            GenerationError::Definition(format!(
                "{}: declares no protocol",
                module.module.name.as_str()
            ))
        })?;
        let mut summary = vec![
            format!("{} {}", options.heading, module.describe()),
            format!("protocol {}", protocol.name),
            format!(
                "{} {}",
                module.role.keyword(),
                protocol.find_peer(module.role).name
            ),
        ];

        summary.extend(
            definition
                .schema()
                .types()
                .iter()
                .filter(|declaration| declaration.origin.is_none())
                .map(|declaration| format!("type {}", declaration.name)),
        );

        Ok(vec![OutputFile::new(
            format!(
                "{}.{}.txt",
                module.module.name.as_str(),
                module.role.keyword()
            ),
            summary.join("\n") + "\n",
        )])
    }
}
