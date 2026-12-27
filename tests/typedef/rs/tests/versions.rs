use std::path::Path;
use std::{env, fs};

use typecast_binary::{Binary, EncodeFailure, Error};
use typecast_core::{Codec, Decode, Encode};

#[rustfmt::skip]
#[path = "../../../../libs/typecast/rs/typecast-json/tests/support/ruler.generated.rs"]
mod ruler;

use ruler::{Ruler, Unit};

#[test]
fn should_restore_the_default_for_marks_before_minor_one() {
    let value = Ruler {
        length: 300,
        marks: 9,
    };

    for (minor, expected, marks) in [(0, &[0xac, 2][..], 5), (1, &[0xac, 2, 9][..], 9)] {
        let mut writer = Binary::create_writer(Vec::new(), minor);

        Encode::<Binary>::encode(&value, &mut writer).unwrap();

        let bytes = writer.into_bytes();

        assert_eq!(bytes, expected);
        if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
            fs::write(
                Path::new(&folder).join(format!("ruler-1.{minor}.bin")),
                bytes,
            )
            .unwrap();
        }

        let mut reader = Binary::create_reader(expected, minor, false);
        let decoded: Ruler = Decode::<Binary>::decode(&mut reader).unwrap();

        reader.verify_end().unwrap();
        assert_eq!(decoded, Ruler { length: 300, marks });
    }
}

#[test]
fn should_reject_inches_before_minor_one() {
    let mut writer = Binary::create_writer(Vec::new(), 0);

    assert_eq!(
        Encode::<Binary>::encode(&Unit::Inch, &mut writer),
        Err(Error::Encode(EncodeFailure::Unavailable))
    );
}
