use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::PathBuf;

use typecast_binary::{Binary, BinaryReader, BinaryWriter, Error};
use typecast_core::{Decode, Encode};

use crate::repository::Repository;

pub fn encode_bytes<T: Encode<Binary> + ?Sized>(value: &T) -> Vec<u8> {
    encode(value, BinaryWriter::new())
}

pub fn encode_bytes_at_minor<T: Encode<Binary> + ?Sized>(value: &T, minor: u16) -> Vec<u8> {
    let mut writer = BinaryWriter::new();

    writer.set_minor(minor);

    encode(value, writer)
}

fn encode<T: Encode<Binary> + ?Sized>(value: &T, mut writer: BinaryWriter) -> Vec<u8> {
    value.encode(&mut writer).expect("the test value encodes");

    writer.into_bytes()
}

pub fn convert_peer_value<T: Decode<Binary>>(value: &(impl Encode<Binary> + ?Sized)) -> T {
    decode(&encode_bytes(value)).expect("both modules lay the type out alike")
}

pub fn decode<T: Decode<Binary>>(bytes: &[u8]) -> Result<T, Error> {
    let mut reader = BinaryReader::new(bytes);
    let value = T::decode(&mut reader)?;

    reader.verify_end()?;

    Ok(value)
}

#[must_use]
pub fn format_hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");

        hex
    })
}

#[must_use]
pub fn parse_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).expect("hexadecimal"))
        .collect()
}

pub struct FixtureFile;

impl FixtureFile {
    fn resolve_path() -> PathBuf {
        Repository::resolve_duplex().join("fixtures/binary.json")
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
