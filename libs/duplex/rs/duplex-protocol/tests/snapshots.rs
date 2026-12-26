use duplex_protocol::{Definition, ProtocolEntryReader};
use typedef_schema::{HistoryDefinition, MajorFooter, SchemaLibrary, Version};

use crate::support::definition::ProtocolFixture;
use crate::support::versions::VersionFixture;

#[test]
fn should_validate_snapshot_keys() {
    for (body, reason) in [
        ("{ id: u32 } snapshot by missing", "unknown snapshot key"),
        (
            "{ id: u32 } snapshot by id snapshot by id",
            "more than one snapshot key",
        ),
        ("{ id: u32 } -> bool snapshot by id", "only a notification"),
        (
            "{ id: u32, items: Stream<u8> } -> bool snapshot by id",
            "only a notification",
        ),
        ("{ id?: u32 } snapshot by id", "required u32"),
        ("{ id: u32? } snapshot by id", "required u32"),
        ("{ id: u32 = 1 } snapshot by id", "required u32"),
        ("{ id: i32 } snapshot by id", "required u32"),
    ] {
        let error = ProtocolFixture::expect_error_message(Definition::parse(
            &ProtocolFixture::build_position_source(body),
        ));

        assert!(error.contains(reason), "{body}: {error}");
    }
}

#[test]
fn should_preserve_snapshot_keys_in_history() {
    let definition = ProtocolFixture::parse(&ProtocolFixture::build_position_source(
        "{ x: u32, id: u32 } snapshot by id",
    ));
    let entries = definition.to_entries();
    let footer = MajorFooter::default();
    let decoded = ProtocolEntryReader::new(&entries, &footer, &footer)
        .read(Version::new(1, 0), &mut SchemaLibrary::default())
        .unwrap();

    assert_eq!(decoded.to_entries(), entries);
    assert_eq!(decoded.fingerprint(), definition.fingerprint());
    assert_eq!(
        ProtocolFixture::expect_protocol(&decoded).messages()[0]
            .snapshot_key()
            .unwrap()
            .name,
        "id"
    );
}

#[test]
fn should_reject_invalid_snapshot_history() {
    let definition = ProtocolFixture::parse(&ProtocolFixture::build_position_source(
        "{ id: u32, text: string } snapshot by id",
    ));
    let footer = MajorFooter::default();

    for key in [1, 2] {
        let mut entries = definition.to_entries();
        let message = entries
            .iter_mut()
            .find(|entry| entry.name() == "Position" && entry.attributes.len() == 3)
            .unwrap();

        message.attributes[2] = key.into();
        assert!(
            ProtocolEntryReader::new(&entries, &footer, &footer)
                .read(Version::new(1, 0), &mut SchemaLibrary::default())
                .is_err()
        );
    }
}

#[test]
fn should_version_snapshot_keys_by_position() {
    let ordered = ProtocolFixture::build_position_source("{ x: u32, id: u32 }");
    let first = ProtocolFixture::build_position_source("{ x: u32, id: u32 } snapshot by x");
    let second = ProtocolFixture::build_position_source("{ x: u32, id: u32 } snapshot by id");
    let renamed =
        ProtocolFixture::build_position_source("{ x: u32, entity: u32 } snapshot by entity");

    assert_eq!(
        ProtocolFixture::parse(&second).fingerprint(),
        ProtocolFixture::parse(&renamed).fingerprint()
    );
    for (old, new) in [(&ordered, &first), (&first, &ordered), (&first, &second)] {
        assert_ne!(
            ProtocolFixture::parse(old).fingerprint(),
            ProtocolFixture::parse(new).fingerprint()
        );

        let error = ProtocolFixture::expect_error_message(VersionFixture::build_history(&[
            (1, 0, old),
            (1, 1, new),
        ]));

        assert!(error.contains("changes the snapshot key"), "{error}");
        VersionFixture::build_history(&[(1, 0, old), (2, 0, new)]).unwrap();
    }

    let appended = ProtocolFixture::build_position_source(
        "{ x: u32, id: u32 } message Status { id: u32 } snapshot by id",
    );

    VersionFixture::build_history(&[(1, 0, &ordered), (1, 1, &appended)]).unwrap();
}
