use std::path::Path;
use std::{env, fs};

use typecast_binary::{Binary, BinaryReader, Error};
use typecast_core::{Codec, Decode};
use typedef_core::{Requirement, ValidationError};

#[rustfmt::skip]
#[path = "../../../../libs/typecast/rs/typecast-binary/tests/support/strings.generated.rs"]
mod strings;

#[test]
fn should_validate_utf16_fields_by_utf8_length_and_pattern() {
    for (name, body, failure) in [
        ("limit", "東🙂a", None),
        ("bom", "\u{feff}🙂", None),
        ("empty", "", Some(Requirement::MinLength)),
        ("long", "東東東", Some(Requirement::MaxLength)),
        ("newline", "\n", Some(Requirement::Pattern)),
    ] {
        let value = strings::TextSample {
            title: "é".into(),
            body: body.into(),
            labels: [("東".into(), vec!["🙂".into()])].into(),
            lines: vec![None, Some("λ".into())],
            suffix: "Z".into(),
        };
        let bytes = Binary::to_bytes(&value).unwrap();

        assert_eq!(
            Binary::from_bytes::<strings::TextSample>(&bytes).unwrap(),
            value
        );

        let mut reader = BinaryReader::new(&bytes).with_validation(true);
        let result = strings::TextSample::decode(&mut reader);

        if let Some(requirement) = failure {
            assert_eq!(
                result,
                Err(Error::Invalid(
                    ValidationError::new(requirement).prepend_position(1)
                ))
            );
        } else {
            assert_eq!(result.unwrap(), value);
            reader.verify_end().unwrap();
        }

        if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
            fs::write(Path::new(&folder).join(format!("{name}.bin")), bytes).unwrap();
        }
    }
}
