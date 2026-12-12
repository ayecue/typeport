use typecast_binary::BinaryReader;
use typecast_core::BorrowDecode;

use crate::support::declarations::{Output, OutputRef, ScheduledProgram, Settings, SettingsRef};
use crate::support::values::{create_settings, decode, encode};

#[test]
fn should_read_a_struct_back_as_it_was_written() {
    let values = [Settings::default(), create_settings()];

    let decoded_settings = values
        .clone()
        .map(|settings| decode::<Settings>(&encode(&settings)).expect("the settings to decode"));

    assert_eq!(decoded_settings, values);
}

#[test]
fn should_read_the_borrowed_form_of_a_struct_as_its_owned_form() {
    let data = encode(&create_settings());

    let decoded_settings = SettingsRef::decode_ref(&mut BinaryReader::new(&data))
        .expect("the borrowed settings to decode")
        .into_owned();

    assert_eq!(decoded_settings, create_settings());
}

#[test]
fn should_write_the_fields_a_struct_extends_before_its_own() {
    let program = ScheduledProgram {
        name: "backup".to_owned(),
        params: vec!["-q".to_owned()],
        user: "guest".to_owned(),
        delay: 300,
    };

    let data = encode(&program);

    assert_eq!(
        data,
        [b"\x06backup\x01\x02-q\x05guest".as_slice(), &[0xac, 0x02]].concat()
    );
    assert_eq!(decode::<ScheduledProgram>(&data), Ok(program));
}

#[test]
fn should_read_each_variant_of_a_union_back() {
    let outputs = [
        Output::Text("done".to_owned()),
        Output::File {
            path: "/var/log".to_owned(),
            append: true,
        },
        Output::Nothing,
    ];

    let decoded_outputs = outputs.clone().map(|output| {
        let bytes = encode(&output);

        OutputRef::decode_ref(&mut BinaryReader::new(&bytes))
            .expect("the output to decode")
            .into_owned()
    });

    assert_eq!(decoded_outputs, outputs);
}
