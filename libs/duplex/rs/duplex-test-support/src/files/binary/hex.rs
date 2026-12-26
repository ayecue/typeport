use std::fmt::Write;

pub struct Hex;

impl Hex {
    #[must_use]
    pub fn format(bytes: &[u8]) -> String {
        bytes.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");

            hex
        })
    }

    #[must_use]
    pub fn parse(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).expect("hexadecimal"))
            .collect()
    }
}
