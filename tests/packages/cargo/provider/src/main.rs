use sample_provider::{camera, gauge, ruler, text_provider};
use typecast_binary::{Binary, BinaryReader};
use typecast_core::{BorrowDecode, Codec};
use typecast_json::Json;

fn main() {
    for (body, expected) in [
        ("東", &[1, 0x71, 0x67][..]),
        ("🙂", &[2, 0x3d, 0xd8, 0x42, 0xde][..]),
    ] {
        let submit = text_provider::Submit { body: body.into() };
        let bytes = Binary::to_bytes(&submit).unwrap();

        assert_eq!(bytes, expected);

        let view = text_provider::SubmitRef::decode_ref(&mut BinaryReader::new(&bytes)).unwrap();
        let message = view.into_owned();

        drop(bytes);
        assert_eq!(message.body, body);
    }

    let label = camera::Label { text: "東".into() };

    assert_eq!(
        Json::to_bytes(&label).unwrap(),
        r#"{"text":"東"}"#.as_bytes()
    );

    let data = camera::Data {
        reader: 3,
        field_reader: 7,
        foo: 1,
        bar: 2,
        baz: 4,
    };

    assert_eq!(
        Binary::from_bytes::<camera::Data>(&Binary::to_bytes(&data).unwrap()).unwrap(),
        data
    );

    let gauge = gauge::Gauge {
        ruler: ruler::Ruler {
            length: 3,
            marks: 7,
        },
        unit: ruler::Unit::Inch,
        ..gauge::Gauge::default()
    };

    assert_eq!(
        Binary::from_bytes::<gauge::Gauge>(&Binary::to_bytes(&gauge).unwrap()).unwrap(),
        gauge
    );
    assert_eq!(
        Json::from_bytes::<gauge::Gauge>(&Json::to_bytes(&gauge).unwrap()).unwrap(),
        gauge
    );
}
