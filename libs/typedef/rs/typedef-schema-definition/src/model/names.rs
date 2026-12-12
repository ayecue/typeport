#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(Vec<String>);

impl Name {
    #[must_use]
    pub fn from_pascal(text: &str) -> Self {
        let mut words: Vec<String> = Vec::new();

        for char in text.chars() {
            match words.last_mut() {
                Some(word) if !char.is_ascii_uppercase() => word.push(char),
                _ => words.push(char.to_ascii_lowercase().to_string()),
            }
        }

        Self(words)
    }

    #[must_use]
    pub fn from_snake(text: &str) -> Self {
        Self(
            text.split('_')
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    }

    #[must_use]
    pub fn with_prefix(mut self, word: &str) -> Self {
        self.0.insert(0, word.to_owned());

        self
    }

    #[must_use]
    pub fn with_suffix(mut self, word: &str) -> Self {
        self.0.push(word.to_ascii_lowercase());

        self
    }

    #[must_use]
    pub fn extend_pascal(mut self, pascal: &str) -> Self {
        self.0.extend(Self::from_pascal(pascal).0);

        self
    }

    #[must_use]
    pub fn to_pascal(&self) -> String {
        self.0.iter().map(|word| Self::capitalize(word)).collect()
    }

    #[must_use]
    pub fn to_camel(&self) -> String {
        let mut words = self.0.iter();
        let first = words.next().cloned().unwrap_or_default();

        words.fold(first, |name, word| name + &Self::capitalize(word))
    }

    #[must_use]
    pub fn to_snake(&self) -> String {
        self.0.join("_")
    }

    #[must_use]
    pub fn to_kebab(&self) -> String {
        self.0.join("-")
    }

    #[must_use]
    pub fn to_lower(&self) -> String {
        self.0.concat()
    }

    fn capitalize(word: &str) -> String {
        let mut chars = word.chars();

        chars.next().map_or_else(String::new, |first| {
            first.to_ascii_uppercase().to_string() + chars.as_str()
        })
    }
}
