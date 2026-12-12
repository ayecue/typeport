use syn::Path;

pub struct ImportModuleTable {
    modules: Vec<(String, Path)>,
}

impl ImportModuleTable {
    #[must_use]
    pub fn new(modules: impl IntoIterator<Item = (String, Path)>) -> Self {
        Self {
            modules: modules.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn find(&self, schema: &str) -> Option<&Path> {
        self.modules
            .iter()
            .find(|(name, _)| name == schema)
            .map(|(_, path)| path)
    }
}
