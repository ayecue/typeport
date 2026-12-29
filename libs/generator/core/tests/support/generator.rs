use serde::Deserialize;
use typeport_generator_core::{
    DefinitionGenerator, FolderName, GenerationError, GeneratorRegistry, ModuleName, OutputFile,
    ProtocolMigrationModule, ProtocolModule, Role, SchemaMigrationModule, SchemaModule, Support,
    Target,
};

pub struct TestGenerator;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestGeneratorOptions {
    #[serde(default)]
    prefix: String,
}

impl TestGenerator {
    pub fn create_registry() -> GeneratorRegistry {
        GeneratorRegistry::default().with_language(Self)
    }

    pub fn generate(target: &Target) -> Vec<(String, String)> {
        Self::create_registry()
            .generate(target)
            .expect("the target generates")
            .into_iter()
            .map(|file| (file.display_path(&target.output), file.text))
            .collect()
    }

    fn describe(module: &ModuleName) -> String {
        match module.major {
            Some(major) => format!("{}@{major}", module.name.as_str()),
            None => module.name.as_str().to_owned(),
        }
    }
}

impl DefinitionGenerator for TestGenerator {
    type Options = TestGeneratorOptions;

    fn name(&self) -> &'static str {
        "listing"
    }

    fn describe_support(&self) -> Support {
        Support {
            codecs: vec!["binary"],
            roles: vec![Role::Client],
            migrations: true,
        }
    }

    fn name_file(&self, module: &ModuleName, options: &TestGeneratorOptions) -> String {
        format!("{}{}.txt", options.prefix, Self::describe(module))
    }

    fn generate_schema(
        &self,
        module: &SchemaModule<'_>,
        options: &TestGeneratorOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let imports: Vec<&str> = module.imports.iter().map(FolderName::as_str).collect();

        Ok(vec![OutputFile::new(
            self.name_file(&module.module, options),
            format!(
                "schema {} minor={} codecs={:?} imports={imports:?} revision={:?}",
                module.source,
                module.minor,
                module.codecs.iter().collect::<Vec<_>>(),
                module.encoding_revision
            ),
        )])
    }

    fn generate_protocol(
        &self,
        module: &ProtocolModule<'_>,
        options: &TestGeneratorOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(vec![OutputFile::new(
            self.name_file(&module.module, options),
            format!("protocol {}", module.describe()),
        )])
    }

    fn generate_schema_migration(
        &self,
        migration: &SchemaMigrationModule<'_>,
        _options: &TestGeneratorOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(vec![OutputFile::new(
            format!("{}.migration.txt", Self::describe(&migration.older.module)),
            format!(
                "{} -> {} ({})",
                Self::describe(&migration.older.module),
                Self::describe(&migration.newer.module),
                migration.source
            ),
        )])
    }

    fn generate_protocol_migration(
        &self,
        migration: &ProtocolMigrationModule<'_>,
        options: &TestGeneratorOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(vec![OutputFile::new(
            format!(
                "{}.migration.txt",
                self.name_file(&migration.older.module, options)
            ),
            migration.source.clone(),
        )])
    }
}
