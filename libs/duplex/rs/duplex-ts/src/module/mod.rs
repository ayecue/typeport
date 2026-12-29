pub(crate) mod imports;
mod protocol;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

use std::fmt::{self, Display, Formatter};

use duplex_protocol::{Definition, MigrationPlan, Plan, Role, Status};
use oxc_allocator::Allocator;
use typecast_binary_layout_ts::{BinaryCodec, BinaryStatementBuilder};
use typecast_binary_ts::{Binary, TYPECAST_BINARY};
use typedef_schema::MinorVersionTable;
use typedef_ts::{TYPEDEF_CORE, Ts, TsDeclarationBuilder, TsImportTable};

use crate::declaration::{MigrationClass, RoleDeclarationBuilder};

const CORE: &str = "@typeport/duplex-core";
const TRANSPORT: &str = "@typeport/duplex-transport";
const CHANNEL: &str = "@typeport/duplex-channel";
const CLIENT: &str = "@typeport/duplex-client";
const PROVIDER: &str = "@typeport/duplex-provider";
const DUPLEX_GENERATED_CODE_MARKER: &str = "GENERATED_CODE_1_0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Content {
    Role(Role),
    Migration,
}

#[derive(Clone, Copy)]
struct Migration<'a> {
    older_versions: MinorVersionTable<'a, Definition>,
    older_module: &'a str,
    newer_module: &'a str,
    manual: bool,
}

pub struct Module<'a> {
    major: MinorVersionTable<'a, Definition>,
    content: Content,
    source: &'a str,
    core: &'a str,
    transport: &'a str,
    channel: &'a str,
    client: &'a str,
    provider: &'a str,
    typecast_binary: &'a str,
    typedef_core: &'a str,
    migration: Option<Migration<'a>>,
    imports: Option<&'a TsImportTable>,
}

impl<'a> Module<'a> {
    /// `source` is the generated-code header's source, such as `calculator 1.1 for the provider (calculator)`.
    ///
    /// # Panics
    /// The latest minor must declare an available protocol with compatible import minors
    /// and a supported binary encoding revision.
    #[must_use]
    pub fn generate_role(
        major: MinorVersionTable<'a, Definition>,
        role: Role,
        source: &'a str,
    ) -> Self {
        Self::with_protocol(major, Content::Role(role), source)
    }

    fn with_protocol(
        major: MinorVersionTable<'a, Definition>,
        content: Content,
        source: &'a str,
    ) -> Self {
        let latest_minor = major.latest();

        assert!(
            latest_minor.definition.protocol().is_some(),
            "{} declares a protocol",
            latest_minor.version
        );
        assert!(
            *latest_minor.definition.status() != Status::Unavailable,
            "{} is supported",
            latest_minor.version
        );
        if let Err(error) = Plan::new(major).verify_import_minors() {
            panic!("{}: {error}", latest_minor.version);
        }

        Self {
            major,
            content,
            source,
            core: CORE,
            transport: TRANSPORT,
            channel: CHANNEL,
            client: CLIENT,
            provider: PROVIDER,
            typecast_binary: TYPECAST_BINARY,
            typedef_core: TYPEDEF_CORE,
            migration: None,
            imports: None,
        }
    }

    /// # Panics
    /// The older major must precede the newer major, use supported encoding revisions and allow a migration plan.
    #[must_use]
    pub fn generate_migration(
        older_versions: MinorVersionTable<'a, Definition>,
        newer_versions: MinorVersionTable<'a, Definition>,
        older_module: &'a str,
        newer_module: &'a str,
        source: &'a str,
    ) -> Self {
        Self::generate_migration_with_mode(
            older_versions,
            newer_versions,
            older_module,
            newer_module,
            source,
            false,
        )
    }

    /// # Panics
    /// The older major must precede the newer major, use supported encoding revisions and allow a migration plan.
    #[must_use]
    pub fn generate_migration_with_mode(
        older_versions: MinorVersionTable<'a, Definition>,
        newer_versions: MinorVersionTable<'a, Definition>,
        older_module: &'a str,
        newer_module: &'a str,
        source: &'a str,
        manual: bool,
    ) -> Self {
        assert!(
            older_versions.major() < newer_versions.major(),
            "the older major precedes the newer major"
        );

        let older_plan = Plan::new(older_versions);
        let newer_plan = Plan::new(newer_versions);
        let plan_result = if manual {
            MigrationPlan::new_manual(&older_plan, &newer_plan, newer_versions.migration())
        } else {
            MigrationPlan::new(&older_plan, &newer_plan, newer_versions.migration())
        };

        if let Err(error) = plan_result {
            panic!("{error}");
        }

        Self {
            migration: Some(Migration {
                older_versions,
                older_module,
                newer_module,
                manual,
            }),
            ..Self::with_protocol(newer_versions, Content::Migration, source)
        }
    }

    #[must_use]
    pub fn with_imports(mut self, imports: &'a TsImportTable) -> Self {
        self.imports = Some(imports);

        self
    }

    #[must_use]
    pub fn with_core(mut self, core: &'a str) -> Self {
        self.core = core;

        self
    }

    #[must_use]
    pub fn with_transport(mut self, transport: &'a str) -> Self {
        self.transport = transport;

        self
    }

    #[must_use]
    pub fn with_channel(mut self, channel: &'a str) -> Self {
        self.channel = channel;

        self
    }

    #[must_use]
    pub fn with_client(mut self, client: &'a str) -> Self {
        self.client = client;

        self
    }

    #[must_use]
    pub fn with_provider(mut self, provider: &'a str) -> Self {
        self.provider = provider;

        self
    }

    #[must_use]
    pub fn with_typecast_binary(mut self, specifier: &'a str) -> Self {
        self.typecast_binary = specifier;

        self
    }

    #[must_use]
    pub fn with_typedef_core(mut self, specifier: &'a str) -> Self {
        self.typedef_core = specifier;

        self
    }

    fn declares_types(&self) -> bool {
        self.content != Content::Migration
    }

    fn plan(&self) -> Plan<'a> {
        Plan::new(self.major)
    }

    fn header(&self) -> String {
        format!("Generated by typeport from {}; do not edit.", self.source)
    }
}

impl Display for Module<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let plan = self.plan();
        let allocator = Allocator::default();
        let ts = Ts::new(&allocator).with_alias_prefix("Duplex");

        self.reserve_names(&ts, &plan);

        let codec = BinaryStatementBuilder::new(&ts, &Binary, &plan.layout);

        ts.add_header(&self.header());

        let mut body = Vec::new();

        if self.declares_types() && plan.definition.has_imported_types() {
            let imports = self.imports.unwrap_or_else(|| {
                panic!(
                    "{} imports a schema; pass the modules of the imported schemas with `with_imports`",
                    self.major.latest().version
                )
            });

            body.extend(imports.generate_imports(&ts, plan.definition.schema()));
            body.extend(imports.generate_exports(&ts, plan.definition.schema()));
        }

        if self.declares_types() {
            body.extend(codec.requirements().generate_patterns());
        }

        if self.declares_types() {
            let binary = BinaryCodec::new(&codec);

            body.extend(
                TsDeclarationBuilder::new(codec.types(), plan.definition.schema())
                    .with_codec(&binary)
                    .generate_declarations(),
            );
        }

        if let Some(migration) = self.migration {
            let older = Plan::new(migration.older_versions);
            let migration = if migration.manual {
                MigrationPlan::new_manual(&older, &plan, self.major.migration())
            } else {
                MigrationPlan::new(&older, &plan, self.major.migration())
            }
            .expect("`Module::migration` checked the majors can be migrated between");

            body.push(MigrationClass::new(&ts, &migration).generate_declaration());
        }

        if let (Some(protocol), Content::Role(role)) = (&plan.protocol, self.content) {
            body.extend(Self::generate_protocol_declarations(
                &ts, &codec, protocol, role,
            ));
            body.extend(
                RoleDeclarationBuilder::new(&ts, protocol.select_role(role))
                    .generate_declarations(),
            );
        }

        let mut statements = self.generate_imports(&ts, &plan.layout);

        statements.extend(body);

        f.write_str(&ts.print(statements))
    }
}
