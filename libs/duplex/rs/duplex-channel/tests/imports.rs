use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::hooks_client::{
    HookChange, HookChangeRef, Installation, InstallationStatus, InstallationStatusRef,
};
use duplex_test_support::fixtures::measure_provider::Normalize;
use duplex_test_support::fixtures::releases::{Channel, Release, ReleaseTag};
use duplex_test_support::fixtures::units::{Length, Unit};
use typecast_binary::{Binary, BinaryReader, BinaryWriter};
use typecast_core::{BorrowDecode, Decode};

#[test]
fn should_write_an_imported_type_at_the_minor_of_its_schema_that_the_protocol_minor_imports() {
    let normalize = Normalize {
        length: Length {
            value: 3,
            unit: Unit::Inch,
            precision: 2,
        },
    };
    let bytes = BinaryCodec::encode_bytes_at_minor(&normalize, 0);
    let mut writer = BinaryWriter::with_capacity(1 + bytes.len());

    writer.set_minor(0);
    writer.write_byte(42);

    let allocation = writer.as_slice().as_ptr();

    writer.append(&normalize).unwrap();
    assert_eq!(writer.as_slice().as_ptr(), allocation);
    assert_eq!(writer.as_slice()[0], 42);
    assert_eq!(writer.as_slice()[1..], bytes);
    assert_eq!(writer.minor(), 0);

    let mut reader = BinaryReader::new(&bytes).with_minor(0);
    let decoded_message =
        <Normalize as Decode<Binary>>::decode(&mut reader).expect("the message decodes");

    assert_eq!(decoded_message, normalize);
    assert_eq!(BinaryCodec::decode::<Normalize>(&bytes), Ok(normalize));
}

#[test]
fn should_borrow_the_types_of_a_schema_imported_under_an_alias() {
    let notification = InstallationStatus {
        installation: Installation {
            tag: ReleaseTag::Exact {
                name: "hook/v2.0.0".to_owned(),
            },
            previous: Some(ReleaseTag::Label("hook/v1.0.0".to_owned())),
            channel: Channel::Nightly,
            releases: vec![Release {
                tag: ReleaseTag::Latest,
                channel: Channel::Stable,
            }],
        },
    };
    let bytes = BinaryCodec::encode_bytes(&notification);
    let reference = InstallationStatusRef::decode_ref(&mut BinaryReader::new(&bytes))
        .expect("the notification is read");

    assert_eq!(reference.into_owned(), notification);
}

#[test]
fn should_borrow_a_union_variant_with_fields_of_an_imported_union() {
    let change = HookChange::Install {
        tag: Some(ReleaseTag::Exact {
            name: "hook/v2.0.0".to_owned(),
        }),
        channel: None,
    };
    let bytes = BinaryCodec::encode_bytes(&change);
    let reference =
        HookChangeRef::decode_ref(&mut BinaryReader::new(&bytes)).expect("the change is read");

    assert_eq!(reference.into_owned(), change);
}
