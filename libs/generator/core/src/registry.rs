use crate::{
    DefinitionGenerator, FolderGenerator, GenerationError, LanguageFolderGenerator, OutputFile,
    Target,
};

#[derive(Default)]
pub struct GeneratorRegistry {
    generators: Vec<Box<dyn FolderGenerator>>,
}

impl GeneratorRegistry {
    /// A later language with the same name replaces the earlier registration.
    #[must_use]
    pub fn with_language<G: DefinitionGenerator>(self, generator: G) -> Self {
        self.with_folder_generator(Box::new(LanguageFolderGenerator::new(generator)))
    }

    #[must_use]
    pub fn with_folder_generator(mut self, generator: Box<dyn FolderGenerator>) -> Self {
        self.generators
            .retain(|entry| entry.name() != generator.name());
        self.generators.push(generator);

        self
    }

    pub fn list_names(&self) -> impl Iterator<Item = &'static str> {
        self.generators.iter().map(|generator| generator.name())
    }

    pub fn find(&self, name: &str) -> Result<&dyn FolderGenerator, GenerationError> {
        self.generators
            .iter()
            .find(|generator| generator.name() == name)
            .map(AsRef::as_ref)
            .ok_or_else(|| GenerationError::UnknownLanguage {
                name: name.to_owned(),
                languages: self.list_names().map(|name| format!("`{name}`")).collect(),
            })
    }

    pub fn generate(&self, target: &Target) -> Result<Vec<OutputFile>, GenerationError> {
        self.find(&target.language)?.generate(target)
    }
}
