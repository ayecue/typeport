use serde::Deserialize;
use typeport_generator_core::{FolderName, ModuleName, ProtocolModule, Role};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CsOptions {
    /// The namespace of a module: `{Name}` is the module's name in `PascalCase`, `{name}` the name itself.
    pub namespace: String,
    /// The file of a schema's module, with the placeholders of `namespace`; an older major's file also has `{major}`.
    pub file: String,
    /// The file of a protocol role's module, with the placeholders of `file`; `{Role}` is `Client` or `Provider`,
    /// `{role}` the role in lowercase.
    pub protocol_file: String,
}

impl Default for CsOptions {
    fn default() -> Self {
        Self {
            namespace: "Generated".to_owned(),
            file: "{Name}.g.cs".to_owned(),
            protocol_file: "{Name}.{Role}.g.cs".to_owned(),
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

    pub(crate) fn create_file_name(&self, module: &ModuleName) -> String {
        Self::fill_file(&self.file, module)
    }

    pub(crate) fn create_protocol_file_name(&self, module: &ProtocolModule<'_>) -> String {
        let role = match module.role {
            Role::Client => "Client",
            Role::Provider => "Provider",
        };

        let file = self
            .protocol_file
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
