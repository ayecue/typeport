use duplex_test_support::binary::{decode, encode_bytes, encode_bytes_at_minor};
use duplex_test_support::fixtures::hooks_client::{
    HookChange, HookChangeRef, Installation, InstallationStatus, InstallationStatusRef,
};
use duplex_test_support::fixtures::measure_provider::Normalize;
use duplex_test_support::fixtures::releases::{Channel, Release, ReleaseTag};
use duplex_test_support::fixtures::units::{Length, Unit};
use typecast_binary::{Binary, BinaryReader};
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
    let bytes = encode_bytes_at_minor(&normalize, 0);
    let mut reader = BinaryReader::new(&bytes).with_minor(0);
    let decoded_message =
        <Normalize as Decode<Binary>>::decode(&mut reader).expect("the message decodes");

    assert_eq!(decoded_message, normalize);
    assert_eq!(decode::<Normalize>(&bytes), Ok(normalize));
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
    let bytes = encode_bytes(&notification);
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
    let bytes = encode_bytes(&change);
    let reference =
        HookChangeRef::decode_ref(&mut BinaryReader::new(&bytes)).expect("the change is read");

    assert_eq!(reference.into_owned(), change);
}
