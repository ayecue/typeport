use serde::Deserialize;
use typeport_generator_core::{FolderName, ModuleName, ProtocolModule, Role};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CsOptions {
    /// The namespace of a module: `{Name}` is the module's name in `PascalCase`, `{name}` the name itself.
    pub namespace: String,
    /// The file of a schema's module, with the placeholders of `namespace`; an older major's file also has `{major}`.
    pub file: String,
    /// The file of an older major schema's module; `{major}` is its major.
    pub older_file: String,
    /// The file of a schema migration adapter; `{major}` is the older major.
    pub migration_file: String,
    /// The file of a protocol role's module, with the placeholders of `file`; `{Role}` is `Client` or `Provider`,
    /// `{role}` the role in lowercase.
    pub protocol_file: String,
    /// The file of an older major protocol role's module; `{major}` is its major.
    pub older_protocol_file: String,
    /// The file of a protocol migration adapter; `{major}` is the older major.
    pub protocol_migration_file: String,
}

impl Default for CsOptions {
    fn default() -> Self {
        Self {
            namespace: "Generated".to_owned(),
            file: "{Name}.g.cs".to_owned(),
            older_file: "{Name}.V{major}.g.cs".to_owned(),
            migration_file: "{Name}.V{major}.Migration.g.cs".to_owned(),
            protocol_file: "{Name}.{Role}.g.cs".to_owned(),
            older_protocol_file: "{Name}.V{major}.{Role}.g.cs".to_owned(),
            protocol_migration_file: "{Name}.V{major}.{Role}.Migration.g.cs".to_owned(),
        }
    }
}

impl CsOptions {
    #[must_use]
    pub fn with_namespace(mut self, namespace: &str) -> Self {
        namespace.clone_into(&mut self.namespace);

        self
    }

    #[must_use]
    pub fn create_namespace(&self, name: &FolderName) -> String {
        name.fill(&self.namespace)
    }

    #[must_use]
    pub fn create_module_namespace(&self, module: &ModuleName) -> String {
        let base = self.create_namespace(&module.name);

        match module.major {
            Some(major) => format!("{base}.V{major}"),
            None => base,
        }
    }

    pub(crate) fn create_file_name(&self, module: &ModuleName) -> String {
        let template = match module.major {
            Some(_) if !self.file.contains("{major}") => &self.older_file,
            _ => &self.file,
        };

        Self::fill_file(template, module)
    }

    pub(crate) fn create_migration_file_name(&self, older: &ModuleName) -> String {
        Self::fill_file(&self.migration_file, older)
    }

    pub(crate) fn create_protocol_file_name(&self, module: &ProtocolModule<'_>) -> String {
        let template = match module.module.major {
            Some(_) if !self.protocol_file.contains("{major}") => &self.older_protocol_file,
            _ => &self.protocol_file,
        };

        Self::fill_protocol_file(template, module)
    }

    pub(crate) fn create_protocol_migration_file_name(&self, older: &ProtocolModule<'_>) -> String {
        let mut module = older.module.clone();

        if module.major.is_none() {
            module.major = Some(older.versions.major());
        }

        let role = match older.role {
            Role::Client => "Client",
            Role::Provider => "Provider",
        };
        let file = self
            .protocol_migration_file
            .replace("{Role}", role)
            .replace("{role}", older.role.keyword());

        Self::fill_file(&file, &module)
    }

    fn fill_protocol_file(template: &str, module: &ProtocolModule<'_>) -> String {
        let role = match module.role {
            Role::Client => "Client",
            Role::Provider => "Provider",
        };

        let file = template
            .replace("{Role}", role)
            .replace("{role}", module.role.keyword());

        Self::fill_file(&file, &module.module)
    }

    fn fill_file(template: &str, module: &ModuleName) -> String {
        let file = module.name.fill(template);

        match module.major {
            Some(major) => file.replace("{major}", &major.to_string()),
            None => file.replace("{major}", ""),
        }
    }
}
