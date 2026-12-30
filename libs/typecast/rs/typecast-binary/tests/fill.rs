use typecast_binary::{BinaryReader, BinaryWriter};
use typecast_core::{Decode, Encode};

use crate::support::fill::{Level, Task};

#[test]
fn should_fill_fields_an_older_minor_did_not_write() {
    let value = Task {
        client: "root".to_owned(),
        level: Level::High,
        is_urgent: true,
        owner: "ignored".to_owned(),
        priority: 9,
        retries: 9,
        effort: 9,
    };
    let mut writer = BinaryWriter::new();

    writer.set_minor(0);
    value.encode(&mut writer).expect("minor 0 encodes");

    let mut reader = BinaryReader::new(writer.as_slice()).with_minor(0);
    let decoded = Task::decode(&mut reader).expect("minor 1 decodes");

    assert_eq!(decoded.owner, "root");
    assert_eq!(decoded.priority, 2);
    assert_eq!(decoded.retries, 3);
    reader.verify_end().expect("every byte is read");
}

#[test]
fn should_map_both_bool_values() {
    for (is_urgent, effort) in [(true, 8), (false, 5)] {
        let value = Task {
            client: "root".to_owned(),
            level: Level::Low,
            is_urgent,
            owner: "ignored".to_owned(),
            priority: 9,
            retries: 9,
            effort: 9,
        };
        let mut writer = BinaryWriter::new();

        writer.set_minor(0);
        value.encode(&mut writer).expect("minor 0 encodes");

        let mut reader = BinaryReader::new(writer.as_slice()).with_minor(0);
        let decoded = Task::decode(&mut reader).expect("minor 1 decodes");

        assert_eq!(decoded.effort, effort);
    }
}
