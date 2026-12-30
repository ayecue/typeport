mod options;
mod schema;

use duplex_protocol::{MigrationPlan, Plan, Status};
use duplex_ts::Module;
use typecast_binary_ts::TYPECAST_BINARY;
use typedef_ts::{TYPEDEF_CORE, TsImportTable};
use typeport_generator_core::{
    DefinitionGenerator, GenerationError, ModuleName, OutputFile, ProtocolMigrationModule,
    ProtocolModule, Role, SchemaMigrationModule, SchemaModule, Support,
};

pub use crate::options::TsOptions;
use crate::schema::{TsSchemaMigration, TsSchemaModule};

pub const DUPLEX_CORE: &str = "@typeport/duplex-core";
pub const DUPLEX_TRANSPORT: &str = "@typeport/duplex-transport";
pub const DUPLEX_CHANNEL: &str = "@typeport/duplex-channel";
pub const DUPLEX_CLIENT: &str = "@typeport/duplex-client";
pub const DUPLEX_PROVIDER: &str = "@typeport/duplex-provider";

#[derive(Debug, Clone, Copy, Default)]
pub struct TsGenerator;

impl TsGenerator {
    /// Internal generation job for binary codecs whose values live in a separate module.
    pub fn generate_binary_codec(
        &self,
        module: &SchemaModule<'_>,
        definition_module: &str,
        options: &TsOptions,
    ) -> Result<OutputFile, GenerationError> {
        Ok(OutputFile::new(
            self.name_file(&module.module, options),
            TsSchemaModule { module, options }.generate_binary_codec(definition_module)?,
        ))
    }

    fn create_imports(module: &ProtocolModule<'_>, options: &TsOptions) -> TsImportTable {
        TsImportTable::new(
            module
                .imports
                .iter()
                .map(|name| (name.to_snake(), options.create_import_specifier(name))),
        )
    }

    /// Converts `duplex_ts::Module` assertions into errors.
    fn verify_protocol(module: &ProtocolModule<'_>) -> Result<(), GenerationError> {
        module.verify_encoding_revision()?;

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

        Plan::new(module.versions)
            .verify_import_minors()
            .map_err(|error| reject(error.to_string()))
    }

    fn create_file(options: &TsOptions, stem: &str, text: &impl ToString) -> OutputFile {
        OutputFile::new(options.create_file_name(stem), text.to_string())
    }
}

impl DefinitionGenerator for TsGenerator {
    type Options = TsOptions;

    fn name(&self) -> &'static str {
        "ts"
    }

    fn describe_support(&self) -> Support {
        Support {
            codecs: vec!["binary", "json"],
            roles: vec![Role::Client, Role::Provider],
            migrations: true,
        }
    }

    fn name_file(&self, module: &ModuleName, options: &TsOptions) -> String {
        options.create_file_name(&options.create_stem(module))
    }

    fn generate_schema(
        &self,
        module: &SchemaModule<'_>,
        options: &TsOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Ok(vec![OutputFile::new(
            self.name_file(&module.module, options),
            TsSchemaModule { module, options }.generate()?,
        )])
    }

    fn generate_protocol(
        &self,
        module: &ProtocolModule<'_>,
        options: &TsOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        Self::verify_protocol(module)?;

        let imports = Self::create_imports(module, options);
        let source = module.describe();
        let role_module = Module::generate_role(module.versions, module.role, &source)
            .with_core(options.resolve_package(DUPLEX_CORE))
            .with_transport(options.resolve_package(DUPLEX_TRANSPORT))
            .with_channel(options.resolve_package(DUPLEX_CHANNEL))
            .with_client(options.resolve_package(DUPLEX_CLIENT))
            .with_provider(options.resolve_package(DUPLEX_PROVIDER))
            .with_typecast_binary(options.resolve_package(TYPECAST_BINARY))
            .with_typedef_core(options.resolve_package(TYPEDEF_CORE))
            .with_imports(&imports);

        Ok(vec![Self::create_file(
            options,
            &options.create_role_stem(module),
            &role_module,
        )])
    }

    fn generate_schema_migration(
        &self,
        migration: &SchemaMigrationModule<'_>,
        options: &TsOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let mut files = self.generate_schema(&migration.older, options)?;
        let stem = format!("{}.migration", options.create_stem(&migration.older.module));

        files.push(Self::create_file(
            options,
            &stem,
            &TsSchemaMigration { migration, options }.generate(),
        ));

        Ok(files)
    }

    fn generate_protocol_migration(
        &self,
        migration: &ProtocolMigrationModule<'_>,
        options: &TsOptions,
    ) -> Result<Vec<OutputFile>, GenerationError> {
        let (older, newer) = (&migration.older, &migration.newer);

        Self::verify_protocol(newer)?;

        let mut files = self.generate_protocol(older, options)?;

        if older.role != Role::Provider {
            return Ok(files);
        }

        MigrationPlan::new(
            &Plan::new(older.versions),
            &Plan::new(newer.versions),
            newer.versions.migration(),
        )
        .map_err(|error| GenerationError::Definition(error.to_string()))?;

        let older_stem = options.create_role_stem(older);
        let [older_specifier, newer_specifier] = [older, newer]
            .map(|module| options.create_specifier(&options.create_role_stem(module)));
        let source = migration.describe();
        let module = Module::generate_migration_with_mode(
            older.versions,
            newer.versions,
            &older_specifier,
            &newer_specifier,
            &source,
            migration.manual,
        )
        .with_core(options.resolve_package(DUPLEX_CORE))
        .with_transport(options.resolve_package(DUPLEX_TRANSPORT))
        .with_channel(options.resolve_package(DUPLEX_CHANNEL))
        .with_provider(options.resolve_package(DUPLEX_PROVIDER));

        files.push(Self::create_file(
            options,
            &format!("{older_stem}.migration"),
            &module,
        ));

        Ok(files)
    }
}
