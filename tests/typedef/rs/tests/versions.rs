use std::path::Path;
use std::{env, fs};

use serde::Deserialize;
use typecast_binary::{Binary, EncodeFailure, Error};
use typecast_core::{Codec, Decode, Encode};
use typecast_test_support::json::ruler::{Ruler, Unit};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TypedefVector {
    versions: VersionsVector,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionsVector {
    length: u32,
    marks: u32,
    minor0_bytes: Vec<u8>,
    minor0_restored_marks: u32,
    minor1_bytes: Vec<u8>,
    minor1_marks: u32,
}

fn load_vector() -> VersionsVector {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vectors/compatibility.json");
    let text = fs::read_to_string(path).unwrap();

    serde_json::from_str::<TypedefVector>(&text)
        .unwrap()
        .versions
}

#[test]
fn should_restore_the_default_for_marks_before_minor_one() {
    let vector = load_vector();
    let value = Ruler {
        length: vector.length,
        marks: vector.marks,
    };

    for (minor, expected, marks) in [
        (
            0,
            vector.minor0_bytes.as_slice(),
            vector.minor0_restored_marks,
        ),
        (1, vector.minor1_bytes.as_slice(), vector.minor1_marks),
    ] {
        let mut writer = Binary::create_writer(Vec::new(), minor);

        Encode::<Binary>::encode(&value, &mut writer).unwrap();

        let bytes = writer.into_bytes();

        assert_eq!(bytes, expected);
        if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
            let root = Path::new(&folder);

            fs::write(root.join(format!("ruler-1.{minor}.bin")), &bytes).unwrap();

            if env::var_os("TYPEPORT_EXCHANGE_VERIFY").is_some() {
                let ts_bytes =
                    fs::read(root.join(format!("typescript/ruler-1.{minor}.bin"))).unwrap();
                let mut ts_reader = Binary::create_reader(&ts_bytes, minor, false);
                let ts_decoded: Ruler = Decode::<Binary>::decode(&mut ts_reader).unwrap();

                ts_reader.verify_end().unwrap();
                assert_eq!(
                    ts_decoded,
                    Ruler {
                        length: vector.length,
                        marks
                    }
                );

                let dotnet_bytes = fs::read(root.join(format!("upgraded-1.{minor}.bin"))).unwrap();
                let mut dotnet_reader = Binary::create_reader(&dotnet_bytes, 1, false);
                let dotnet_decoded: Ruler = Decode::<Binary>::decode(&mut dotnet_reader).unwrap();

                dotnet_reader.verify_end().unwrap();
                assert_eq!(
                    dotnet_decoded,
                    Ruler {
                        length: vector.length,
                        marks
                    }
                );
            }
        }

        let mut reader = Binary::create_reader(expected, minor, false);
        let decoded: Ruler = Decode::<Binary>::decode(&mut reader).unwrap();

        reader.verify_end().unwrap();
        assert_eq!(
            decoded,
            Ruler {
                length: vector.length,
                marks
            }
        );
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
