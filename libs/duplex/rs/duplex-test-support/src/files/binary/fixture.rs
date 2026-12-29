use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::files::Repository;

pub struct FixtureFile;

impl FixtureFile {
    fn resolve_path() -> PathBuf {
        Repository::resolve_tests().join("duplex/fixtures/binary.json")
    }

    #[must_use]
    pub fn load_all() -> BTreeMap<String, String> {
        let text = std::fs::read_to_string(Self::resolve_path()).expect("the fixtures read");

        serde_json::from_str(&text).expect("the fixtures are a JSON object of strings")
    }

    #[must_use]
    pub fn get(name: &str) -> String {
        Self::load_all()
            .remove(name)
            .unwrap_or_else(|| panic!("a fixture `{name}`"))
    }

    pub fn check(name: &str, actual: &str) {
        let text = std::fs::read_to_string(Self::resolve_path()).expect("the fixtures read");
        let key = format!("\"{name}\": \"");
        let location = text.find(&key).map(|start| {
            let value_start = start + key.len();
            let end = value_start + text[value_start..].find('"').expect("a closed string");

            (value_start, end)
        });

        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            let revision = match location {
                Some((value_start, end)) => {
                    format!("{}{actual}{}", &text[..value_start], &text[end..])
                }
                None => {
                    let last_quote = text.rfind('"').expect("a fixture") + 1;

                    format!(
                        "{},\n  \"{name}\": \"{actual}\"{}",
                        &text[..last_quote],
                        &text[last_quote..]
                    )
                }
            };

            std::fs::write(Self::resolve_path(), revision).expect("the fixtures write");

            return;
        }

        let expectation = location.map(|(value_start, end)| &text[value_start..end]);

        assert_eq!(Some(actual), expectation, "the fixture `{name}`");
    }
}
